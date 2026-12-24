//! The app's folder: its Documents, which the Files app shows, and which
//! File ▸ Open lists, the document last written first.
//!
//! The document last open is kept by its name in the folder and not its
//! path: iOS moves an app's folder when it installs the app again.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The default the last document's name is kept under.
const LAST: &str = "document.last";

/// How many documents the menu holds.
const MAX: usize = 30;

/// The app's Documents folder.
pub fn folder() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join("Documents")
}

/// Whether the file called `name` is one Flower opens.
fn opens(name: &Path) -> bool {
    let Some(ext) = name.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let ext = ext.to_ascii_lowercase();
    super::document::TYPES
        .iter()
        .any(|(_, _, e)| e.contains(&ext.as_str()))
        || crate::data::extensions().contains(&ext.as_str())
}

/// The documents in the folder, the one last written first.
pub fn list() -> Vec<PathBuf> {
    let mut found: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| {
            let written = e.metadata().and_then(|m| m.modified());
            (written.unwrap_or(SystemTime::UNIX_EPOCH), e.path())
        })
        .filter(|(_, p)| opens(p) && p.is_file())
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().take(MAX).map(|(_, p)| p).collect()
}

/// Each document's name in the menu: its file's, no two of which are the
/// same in one folder.
pub fn labels(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|p| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

/// `path` was opened or saved: it is what the app opens on next.
pub fn note(path: &Path) {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        super::defaults::set(LAST, name);
    }
    crate::menus::changed();
}

/// The document last open, if it is still in the folder.
pub fn last() -> Option<PathBuf> {
    let path = folder().join(super::defaults::string(LAST)?);
    path.is_file().then_some(path)
}

/// Clear Menu: none here, where the list is the folder's files.
pub fn clear() {}

/// `path`, or where there is a file there, the first of its name with a
/// number after it where there is none.
pub fn free(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    std::iter::once(path.to_path_buf())
        .chain((2..).map(|n| path.with_file_name(format!("{stem} {n}{ext}"))))
        .find(|p| !p.exists())
        .expect("a number no file has")
}

/// `name` as a file's in one folder: no separators, and not hidden.
pub fn named(name: &str) -> String {
    name.trim().trim_start_matches('.').replace(['/', ':'], "-")
}

/// What was typed as a name, with the first of `extensions` after it if it
/// has none of them; `None` for nothing typed.
pub fn typed(name: &str, extensions: &[&str]) -> Option<String> {
    let name = named(name);
    if name.is_empty() {
        return None;
    }
    let has = Path::new(&name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.contains(&e.to_ascii_lowercase().as_str()));
    match extensions.first() {
        Some(ext) if !has => Some(format!("{name}.{ext}")),
        _ => Some(name),
    }
}
