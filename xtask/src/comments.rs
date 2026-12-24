//! A comment that names a source file by its path names one that exists.
//!
//! rustdoc resolves the code a comment links to (`scripts/check-doc-links.sh`);
//! this reads the paths, which rustdoc does not. It is a test, so
//! `ship ci test` runs it.

use crate::util::root;
use std::collections::BTreeSet;
use std::process::Command;

/// The files whose comments are read, by extension. Not Swift's: nothing
/// here compiles it, and a Mac's scripts do.
const READ: &[&str] = &["rs", "toml", "sh", "yml", "figl"];

/// The files looked for. Pages (`.md`) are not here: most of those named are
/// a made-up document's.
const NAMED: &[&str] = &[
    "rs", "ts", "js", "css", "html", "sh", "toml", "jsonc", "swift", "yml", "figl", "nix",
];

/// Kept for what it was, and naming files as they stood then.
const ARCHIVED: &[&str] = &["archive/", "spikes/"];

/// Paths in other repositories, in a build's output, or made up.
const ELSEWHERE: &[&str] = &["apps/diaryx/Cargo.toml"];

fn check() -> Result<(), String> {
    let root = root();
    let listed = Command::new("git")
        .current_dir(&root)
        .args(["ls-files", "--cached", "--others", "--exclude-standard"])
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !listed.status.success() {
        return Err("git ls-files failed".into());
    }
    let files: BTreeSet<String> = String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter(|path| root.join(path).is_file())
        .map(str::to_owned)
        .collect();
    let mut dangling = Vec::new();
    for file in &files {
        let read = file
            .rsplit_once('.')
            .is_some_and(|(_, e)| READ.contains(&e));
        if !read || ARCHIVED.iter().any(|dir| file.starts_with(dir)) {
            continue;
        }
        let marker = if file.ends_with(".rs") { "//" } else { "#" };
        let text = std::fs::read_to_string(root.join(file)).map_err(|e| format!("{file}: {e}"))?;
        for (number, line) in text.lines().enumerate() {
            for path in paths(line, marker) {
                if !ELSEWHERE.contains(&path) && !exists(path, &files) {
                    dangling.push(format!("{file}:{}: {path}", number + 1));
                }
            }
        }
    }
    if dangling.is_empty() {
        return Ok(());
    }
    Err(format!(
        "comments name files that do not exist:\n  {}",
        dangling.join("\n  ")
    ))
}

/// The source paths a comment line names; none for a line of code. figl
/// writes a nested comment after its `>`s.
fn paths<'a>(line: &'a str, marker: &str) -> Vec<&'a str> {
    let line = line.trim_start_matches([' ', '\t', '>']);
    if !line.starts_with(marker) {
        return Vec::new();
    }
    line.trim_start_matches(['/', '!', '#'])
        .split(|c: char| !(c.is_ascii_alphanumeric() || "_-./:~@<>$*{}".contains(c)))
        .map(|word| word.split("::").next().unwrap_or(word))
        .map(|word| word.trim_end_matches(['.', ':']))
        // `file.rs:12` is a line of the file.
        .map(|word| match word.rsplit_once(':') {
            Some((path, line)) if line.bytes().all(|b| b.is_ascii_digit()) => path,
            _ => word,
        })
        .filter(|word| word.contains('/') && !word.contains([':', '~', '@', '<', '$', '*', '{']))
        .filter(|word| {
            word.rsplit_once('.')
                .is_some_and(|(stem, ext)| !stem.ends_with('/') && NAMED.contains(&ext))
        })
        .collect()
}

/// Whether `path` is a file here, given whole or from any directory down.
fn exists(path: &str, files: &BTreeSet<String>) -> bool {
    let tail = path.trim_start_matches("../").trim_start_matches("./");
    let end = format!("/{tail}");
    files.contains(tail) || files.iter().any(|f| f.ends_with(&end))
}

#[test]
fn every_file_a_comment_names_exists() {
    if let Err(dangling) = check() {
        panic!("{dangling}");
    }
}

#[test]
fn a_path_is_read_out_of_the_prose_around_it() {
    assert_eq!(paths("//! See (`a/b.rs`).", "//"), ["a/b.rs"]);
    assert_eq!(
        paths("/// a/b.rs:12, and ../c/d.ts::name", "//"),
        ["a/b.rs", "../c/d.ts"]
    );
    assert_eq!(paths("> > # (scripts/a.sh)", "#"), ["scripts/a.sh"]);
    let elsewhere = "/// https://example.com/a.js and ~/x/y.rs and <root>/z.toml";
    assert!(paths(elsewhere, "//").is_empty());
    assert!(paths("let a = \"b/c.rs\";", "//").is_empty());
}

#[test]
fn a_missing_file_is_missed() {
    let files = BTreeSet::from(["x/src/a.rs".to_owned()]);
    assert!(exists("src/a.rs", &files));
    assert!(!exists("src/b.rs", &files));
}
