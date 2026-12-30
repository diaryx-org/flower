//! The fonts the page is served with, written as the page is built: each of
//! Typst's as a file, as are the grammars its code is highlighted by, each
//! language's hyphenation patterns and the models Thai and its like are broken
//! into lines by; and `catalog.json`, by which the page knows them all and
//! fetches each when a document asks for it
//! (`crates/flower-pages/src/fonts.rs`). The app's own faces are among them.

use std::path::Path;

/// Write them into `dir`.
pub fn write(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let files = twig_export::fonts::embedded();
    let catalog = twig_export::fonts::catalog(files.iter().map(|(n, d)| (n.as_str(), &d[..])));
    std::fs::write(dir.join("catalog.json"), catalog)?;
    for (name, data) in files {
        std::fs::write(dir.join(name), data)?;
    }
    Ok(())
}
