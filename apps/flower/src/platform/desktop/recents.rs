//! File ▸ Open Recent: the documents last opened or saved, newest first,
//! which the Mac's document controller keeps there and the app keeps here.
//!
//! The list is a file beside the settings, `<config>/flower/recents`, a path
//! per line, read once and written at every change. A file no longer where
//! it was is left out of the menu, and dropped from the list the next time
//! it changes.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// How many documents the menu holds.
pub const MAX: usize = 10;

thread_local! {
    static LIST: RefCell<Option<Vec<PathBuf>>> = const { RefCell::new(None) };
}

fn file() -> Option<PathBuf> {
    super::defaults::folder().map(|f| f.join("recents"))
}

fn with<T>(f: impl FnOnce(&mut Vec<PathBuf>) -> T) -> T {
    LIST.with_borrow_mut(|list| {
        let list = list.get_or_insert_with(|| {
            file()
                .and_then(|f| std::fs::read_to_string(f).ok())
                .map(|t| parse(&t))
                .unwrap_or_default()
        });
        f(list)
    })
}

fn parse(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .take(MAX)
        .collect()
}

fn store(list: &[PathBuf]) {
    let Some(f) = file() else { return };
    let text: String = list
        .iter()
        .filter_map(|p| p.to_str())
        .map(|p| format!("{p}\n"))
        .collect();
    if let Some(dir) = f.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&f, text) {
        eprintln!("{}: {e}", f.display());
    }
}

/// `list` with `path` at its head, once, and the files that are gone
/// dropped.
fn noted(list: &[PathBuf], path: &Path, exists: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    std::iter::once(path.to_path_buf())
        .chain(
            list.iter()
                .filter(|p| p.as_path() != path && exists(p))
                .cloned(),
        )
        .take(MAX)
        .collect()
}

/// The documents to offer, newest first: those still where they were.
pub fn list() -> Vec<PathBuf> {
    with(|list| list.iter().filter(|p| p.is_file()).cloned().collect())
}

/// `path` was opened or saved: put it at the head of the list.
pub fn note(path: &Path) {
    // A path the list cannot write a line of is not kept.
    if path.to_str().is_none_or(|s| s.contains('\n')) {
        return;
    }
    let changed = with(|list| {
        if list.first().map(PathBuf::as_path) == Some(path) {
            return false;
        }
        *list = noted(list, path, Path::is_file);
        store(list);
        true
    });
    if changed {
        crate::menus::changed();
    }
}

/// File ▸ Open Recent ▸ Clear Menu.
pub fn clear() {
    with(|list| {
        list.clear();
        store(list);
    });
    crate::menus::changed();
}

/// Each document's name in the menu: its file's name, and where two share
/// one, its folder's after it.
pub fn labels(paths: &[PathBuf]) -> Vec<String> {
    let name = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.display().to_string())
    };
    paths
        .iter()
        .map(|p| {
            let n = name(p);
            let shared = paths.iter().filter(|q| name(q) == n).count() > 1;
            match p.parent().and_then(Path::file_name) {
                Some(folder) if shared => format!("{n} — {}", folder.to_string_lossy()),
                _ => n,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(ps: &[&str]) -> Vec<PathBuf> {
        ps.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn a_document_noted_goes_to_the_head_once() {
        let list = paths(&["/a.md", "/b.md", "/c.md"]);
        let got = noted(&list, Path::new("/c.md"), |_| true);
        assert_eq!(got, paths(&["/c.md", "/a.md", "/b.md"]));
    }

    #[test]
    fn the_list_holds_the_newest_ten_and_drops_files_that_are_gone() {
        let list: Vec<PathBuf> = (0..MAX)
            .map(|i| PathBuf::from(format!("/{i}.md")))
            .collect();
        let got = noted(&list, Path::new("/new.md"), |p| p != Path::new("/3.md"));
        assert_eq!(got.len(), MAX);
        assert_eq!(got[0], Path::new("/new.md"));
        assert!(!got.contains(&PathBuf::from("/3.md")));
        assert_eq!(got[MAX - 1], Path::new("/9.md"));
    }

    #[test]
    fn a_line_is_a_path() {
        assert_eq!(parse("/a.md\n\n/b b.md\n"), paths(&["/a.md", "/b b.md"]));
    }

    #[test]
    fn two_files_of_one_name_are_told_apart_by_their_folders() {
        let got = labels(&paths(&["/x/notes.md", "/y/notes.md", "/x/plan.dj"]));
        assert_eq!(got, ["notes.md — x", "notes.md — y", "plan.dj"]);
    }
}
