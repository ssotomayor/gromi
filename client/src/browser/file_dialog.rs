//! A page's picker gives bytes, not a path, and every caller here reads a path.
//! Until picked files have somewhere to live (#731) each ask says so.

use std::path::{Path, PathBuf};

pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "avif", "bmp"];
pub const STORED_IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];

const UNAVAILABLE: &str = "Choosing a file is not available in the browser yet.";

pub struct PickedFile {
    path: PathBuf,
}

impl std::ops::Deref for PickedFile {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

pub async fn pick_file(_filters: &[(&str, &[&str])]) -> Result<Option<PickedFile>, String> {
    Err(UNAVAILABLE.into())
}

pub async fn pick_files(_filters: &[(&str, &[&str])]) -> Result<Vec<PickedFile>, String> {
    Err(UNAVAILABLE.into())
}

pub async fn save_file(_name: &str) -> Result<Option<PathBuf>, String> {
    Err("Saving a file is not available in the browser yet.".into())
}

pub async fn pick_folder(_start: &Path) -> Result<Option<PathBuf>, String> {
    Err(UNAVAILABLE.into())
}
