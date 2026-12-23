//! A page's picker hands over bytes, never a path, and every caller here reads a
//! path. A picked file is held in memory under one (`gromi_rt::fs::hold`) while its
//! `PickedFile` lives; a save is a download, whose folder is the browser's to choose.

use std::path::{Path, PathBuf};

use wasm_bindgen::prelude::*;

pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "avif", "bmp"];
pub const STORED_IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];

/// The whole file is read into the tab's memory before anything can refuse it.
const MAX_PICKED_BYTES: f64 = 64.0 * 1024.0 * 1024.0;

#[wasm_bindgen(inline_js = r#"
export function gromi_pick(accept, multiple, max) {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = accept;
    input.multiple = multiple;
    input.style.display = 'none';
    const done = (files) => { input.remove(); resolve(files); };
    input.addEventListener('cancel', () => done([]), { once: true });
    input.addEventListener('change', async () => {
      const out = [];
      for (const file of input.files) {
        out.push(file.name, file.size > max ? null : new Uint8Array(await file.arrayBuffer()));
      }
      done(out);
    }, { once: true });
    document.body.appendChild(input);
    input.click();
  });
}
export function gromi_download(name, bytes) {
  const url = URL.createObjectURL(new Blob([bytes]));
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.style.display = 'none';
  document.body.appendChild(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60000);
}
"#)]
extern "C" {
    fn gromi_pick(accept: &str, multiple: bool, max: f64) -> js_sys::Promise;
    fn gromi_download(name: &str, bytes: &[u8]);
}

pub struct PickedFile {
    path: PathBuf,
}

impl std::ops::Deref for PickedFile {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl Drop for PickedFile {
    fn drop(&mut self) {
        gromi_rt::fs::release(&self.path);
    }
}

async fn pick(filters: &[(&str, &[&str])], multiple: bool) -> Result<Vec<PickedFile>, String> {
    let accept = filters
        .iter()
        .flat_map(|(_, extensions)| extensions.iter())
        .map(|extension| format!(".{extension}"))
        .collect::<Vec<_>>()
        .join(",");
    let picked =
        wasm_bindgen_futures::JsFuture::from(gromi_pick(&accept, multiple, MAX_PICKED_BYTES))
            .await
            .map_err(|_| "The browser could not read that file.".to_string())?;
    let entries = js_sys::Array::from(&picked);
    let mut files = Vec::new();
    for index in (0..entries.length()).step_by(2) {
        let name = entries.get(index).as_string().unwrap_or_default();
        let bytes = entries.get(index + 1);
        if bytes.is_null() {
            return Err("That file is too large to open in the browser.".into());
        }
        // The name is a stranger's: only its last component is kept as one.
        let name = Path::new(&name)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".into());
        let path = PathBuf::from(format!("/gromi-picked/{}/{name}", uuid::Uuid::new_v4()));
        gromi_rt::fs::hold(&path, js_sys::Uint8Array::from(bytes).to_vec());
        files.push(PickedFile { path });
    }
    Ok(files)
}

pub async fn pick_file(filters: &[(&str, &[&str])]) -> Result<Option<PickedFile>, String> {
    Ok(pick(filters, false).await?.into_iter().next())
}

pub async fn pick_files(filters: &[(&str, &[&str])]) -> Result<Vec<PickedFile>, String> {
    pick(filters, true).await
}

/// Only the name: `download` is what writes, and the browser decides where.
pub async fn save_file(name: &str) -> Result<Option<PathBuf>, String> {
    Ok(Some(PathBuf::from(name)))
}

pub fn download(path: &Path, bytes: &[u8]) {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "download".into());
    gromi_download(&name, bytes);
}

pub async fn pick_folder(_start: &Path) -> Result<Option<PathBuf>, String> {
    Err("A browser keeps your keys in its own storage, not in a folder.".into())
}
