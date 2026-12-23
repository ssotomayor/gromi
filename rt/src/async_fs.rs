//! Blob files, awaited. Natively tokio's. A page has no blob store yet (#731),
//! so there nothing is ever found and a caller fetches again.

#[cfg(not(target_family = "wasm"))]
pub use tokio::fs::{create_dir_all, metadata, read};
#[cfg(target_family = "wasm")]
pub use web::*;

#[cfg(target_family = "wasm")]
mod web {
    use std::io;
    use std::path::Path;

    use crate::clock::SystemTime;

    fn missing() -> io::Error {
        io::Error::new(io::ErrorKind::NotFound, "a page keeps no blobs yet")
    }

    /// Never made: it only gives a caller's use of a found file its types.
    pub struct Metadata(std::convert::Infallible);

    impl Metadata {
        pub fn is_file(&self) -> bool {
            match self.0 {}
        }

        pub fn len(&self) -> u64 {
            match self.0 {}
        }

        pub fn is_empty(&self) -> bool {
            match self.0 {}
        }

        pub fn modified(&self) -> io::Result<SystemTime> {
            match self.0 {}
        }
    }

    pub async fn metadata(_path: impl AsRef<Path>) -> io::Result<Metadata> {
        Err(missing())
    }

    pub async fn read(_path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
        Err(missing())
    }

    pub async fn create_dir_all(_path: impl AsRef<Path>) -> io::Result<()> {
        Ok(())
    }
}
