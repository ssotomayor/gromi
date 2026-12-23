//! Small files under std's names. Natively these *are* std's; a page has no
//! file system, so a path is a `localStorage` key there. Not for blobs.

#[cfg(not(target_family = "wasm"))]
pub use native::*;
#[cfg(target_family = "wasm")]
pub use web::*;

#[cfg(not(target_family = "wasm"))]
mod native {
    use std::io;
    use std::path::{Path, PathBuf};

    pub use std::fs::{
        File, create_dir_all, read, read_to_string, remove_dir_all, remove_file, rename, write,
    };

    pub fn exists(path: impl AsRef<Path>) -> bool {
        path.as_ref().exists()
    }

    /// What is directly inside, in no order; an entry that cannot be read is left out.
    pub fn read_dir(dir: impl AsRef<Path>) -> io::Result<Vec<PathBuf>> {
        Ok(std::fs::read_dir(dir)?
            .flatten()
            .map(|entry| entry.path())
            .collect())
    }

    /// Readers see a complete file, with 0600 before any byte lands.
    pub fn write_private(path: impl AsRef<Path>, content: impl AsRef<[u8]>) -> io::Result<()> {
        use std::io::Write;
        let path = path.as_ref();
        let (Some(parent), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str()))
        else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "path has no parent or no file name",
            ));
        };
        let tmp = parent.join(format!(".{name}.{}.tmp", uuid::Uuid::new_v4()));
        {
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut file = opts.open(&tmp)?;
            file.write_all(content.as_ref())
                .and_then(|()| file.sync_all())?;
        }
        std::fs::rename(&tmp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_private_write_replaces_the_file_whole_and_leaves_nothing_beside_it() {
            let dir = std::env::temp_dir().join(format!("gromi-rt-fs-{}", uuid::Uuid::new_v4()));
            create_dir_all(&dir).unwrap();
            let path = dir.join("settings.json");
            write_private(&path, "first").unwrap();
            write_private(&path, b"second").unwrap();
            assert_eq!(read_to_string(&path).unwrap(), "second");
            assert!(exists(&path));
            assert_eq!(read_dir(&dir).unwrap(), std::slice::from_ref(&path));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(&path).unwrap().permissions().mode();
                assert_eq!(mode & 0o777, 0o600);
            }
            remove_dir_all(&dir).unwrap();
        }

        #[test]
        fn a_private_write_into_a_missing_folder_is_an_error() {
            let dir = std::env::temp_dir().join(format!("gromi-rt-fs-{}", uuid::Uuid::new_v4()));
            assert!(write_private(dir.join("settings.json"), "x").is_err());
            assert!(!exists(&dir));
            assert_eq!(read_dir(&dir).unwrap_err().kind(), io::ErrorKind::NotFound);
        }
    }
}

#[cfg(target_family = "wasm")]
mod web {
    use std::io;
    use std::path::{Path, PathBuf};

    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::Storage;

    thread_local! {
        static HELD: std::cell::RefCell<std::collections::HashMap<PathBuf, std::rc::Rc<[u8]>>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }

    /// A page is handed a picked file's bytes, never a path. Held here under one so the
    /// code that reads a path can; memory only, until `release`.
    pub fn hold(path: impl Into<PathBuf>, bytes: Vec<u8>) {
        HELD.with(|held| held.borrow_mut().insert(path.into(), bytes.into()));
    }

    pub fn release(path: impl AsRef<Path>) {
        HELD.with(|held| held.borrow_mut().remove(path.as_ref()));
    }

    pub(crate) fn held(path: &Path) -> Option<std::rc::Rc<[u8]>> {
        HELD.with(|held| held.borrow().get(path).cloned())
    }

    /// As much of `std::fs::File` as reading a picked or stored file takes.
    pub struct File(io::Cursor<std::rc::Rc<[u8]>>);

    pub struct Metadata(u64);

    impl Metadata {
        pub fn is_file(&self) -> bool {
            true
        }

        pub fn len(&self) -> u64 {
            self.0
        }

        pub fn is_empty(&self) -> bool {
            self.0 == 0
        }
    }

    impl File {
        pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
            let path = path.as_ref();
            let bytes = match held(path) {
                Some(bytes) => bytes,
                None => read(path)?.into(),
            };
            Ok(Self(io::Cursor::new(bytes)))
        }

        pub fn metadata(&self) -> io::Result<Metadata> {
            Ok(Metadata(self.0.get_ref().len() as u64))
        }
    }

    impl io::Read for File {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.0.read(buffer)
        }
    }

    impl io::Seek for File {
        fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
            self.0.seek(to)
        }
    }

    const PREFIX: &str = "gromi-file:";
    /// One origin gets about 5 MB for everything; a blob here would starve the settings.
    pub const MAX_FILE_BYTES: usize = 512 * 1024;

    fn js_error(what: &str, error: JsValue) -> io::Error {
        let detail = js_sys::Error::from(error).message();
        io::Error::other(format!("page storage: {what}: {detail}"))
    }

    fn storage() -> io::Result<Storage> {
        let found = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("localStorage"))
            .map_err(|error| js_error("unavailable", error))?;
        if found.is_undefined() || found.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "page storage: this page has no localStorage",
            ));
        }
        Ok(found.unchecked_into())
    }

    fn key(path: &Path) -> io::Result<String> {
        let path = path.to_str().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "path is not valid UTF-8")
        })?;
        Ok(format!("{PREFIX}{path}"))
    }

    fn missing(path: &Path) -> io::Error {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} is not in page storage", path.display()),
        )
    }

    fn stored(path: &Path) -> io::Result<Option<String>> {
        storage()?
            .get_item(&key(path)?)
            .map_err(|error| js_error("read", error))
    }

    fn keys_under(storage: &Storage, dir: &Path) -> io::Result<Vec<String>> {
        let dir = key(dir)?;
        let prefix = format!("{}/", dir.trim_end_matches('/'));
        let length = storage.length().map_err(|error| js_error("list", error))?;
        let mut found = Vec::new();
        for index in 0..length {
            let name = storage
                .key(index)
                .map_err(|error| js_error("list", error))?;
            found.extend(name.filter(|name| name.starts_with(&prefix)));
        }
        Ok(found)
    }

    pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
        let path = path.as_ref();
        if let Some(bytes) = held(path) {
            return Ok(bytes.to_vec());
        }
        let value = stored(path)?.ok_or_else(|| missing(path))?;
        match value.split_at_checked(1) {
            Some(("t", text)) => Ok(text.as_bytes().to_vec()),
            Some(("b", encoded)) => STANDARD
                .decode(encoded)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "page storage: not a value this app wrote",
            )),
        }
    }

    pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
        String::from_utf8(read(path)?)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    pub fn write(path: impl AsRef<Path>, content: impl AsRef<[u8]>) -> io::Result<()> {
        let content = content.as_ref();
        if content.len() > MAX_FILE_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                format!("page storage: {} bytes is over the limit", content.len()),
            ));
        }
        let value = match std::str::from_utf8(content) {
            Ok(text) => format!("t{text}"),
            Err(_) => format!("b{}", STANDARD.encode(content)),
        };
        storage()?
            .set_item(&key(path.as_ref())?, &value)
            .map_err(|error| js_error("write", error))
    }

    /// A page's storage is its origin's alone, and one `setItem` is whole or absent.
    pub fn write_private(path: impl AsRef<Path>, content: impl AsRef<[u8]>) -> io::Result<()> {
        write(path, content)
    }

    pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
        let path = path.as_ref();
        if stored(path)?.is_none() {
            return Err(missing(path));
        }
        storage()?
            .remove_item(&key(path)?)
            .map_err(|error| js_error("remove", error))
    }

    pub fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
        let from = from.as_ref();
        let value = stored(from)?.ok_or_else(|| missing(from))?;
        let storage = storage()?;
        storage
            .set_item(&key(to.as_ref())?, &value)
            .map_err(|error| js_error("write", error))?;
        storage
            .remove_item(&key(from)?)
            .map_err(|error| js_error("remove", error))
    }

    /// Folders are only the paths of what is in them.
    pub fn create_dir_all(_path: impl AsRef<Path>) -> io::Result<()> {
        Ok(())
    }

    pub fn remove_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
        let storage = storage()?;
        for name in keys_under(&storage, path.as_ref())? {
            storage
                .remove_item(&name)
                .map_err(|error| js_error("remove", error))?;
        }
        Ok(())
    }

    /// The files directly under a folder; one that was never written to is empty, not missing.
    pub fn read_dir(dir: impl AsRef<Path>) -> io::Result<Vec<PathBuf>> {
        let dir = dir.as_ref();
        let inside = key(dir)?.trim_end_matches('/').len() + 1;
        Ok(keys_under(&storage()?, dir)?
            .into_iter()
            .filter(|name| !name[inside..].contains('/'))
            .map(|name| PathBuf::from(&name[PREFIX.len()..]))
            .collect())
    }

    pub fn exists(path: impl AsRef<Path>) -> bool {
        let path = path.as_ref();
        matches!(stored(path), Ok(Some(_)))
            || storage()
                .and_then(|storage| keys_under(&storage, path))
                .is_ok_and(|inside| !inside.is_empty())
    }
}
