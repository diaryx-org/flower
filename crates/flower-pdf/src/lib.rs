//! A document's PDF, as something a page can fetch the writer of
//! ([`flower_plugin`]).
//!
//! Typst lays a document out and a second half of it writes the PDF. A page
//! needs the first to show anything and the second only when a person asks
//! for the file, so [`Pdf`] has both in a module of its own. It is told all
//! the page's own Typst was: the words, and the fonts they were set in. So it
//! sets the same pages, and fetches nothing.

use std::path::Path;

use serde::{Deserialize, Serialize};
use twig_export::Words;
use twig_export::fonts::Shelf;
use twig_export::pdf::Typesetter;

/// The writer: a document to its PDF.
pub struct Pdf;

/// A document to write, and what the page set it with.
#[derive(Serialize, Deserialize)]
pub struct Ask {
    words: Words,
    /// The shelf's ([`Shelf::catalog`]).
    catalog: String,
    fonts: Vec<File>,
    today: (i32, u8, u8),
}

#[derive(Serialize, Deserialize)]
struct File {
    name: String,
    #[serde(with = "bytes")]
    data: Vec<u8>,
}

/// The PDF's bytes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Written(#[serde(with = "bytes")] pub Vec<u8>);

impl Ask {
    /// `words`, to be set with what `shelf` has been given and dated `today`
    /// (year, month, day).
    pub fn new(words: Words, shelf: &Shelf, today: (i32, u8, u8)) -> Self {
        Ask {
            words,
            catalog: shelf.catalog().to_owned(),
            fonts: (shelf.given().into_iter())
                .map(|(name, data)| File {
                    name,
                    data: data.to_vec(),
                })
                .collect(),
            today,
        }
    }
}

impl flower_plugin::Interface for Pdf {
    const NAME: &'static str = "pdf";
    type Ask = Ask;
    type Answer = Written;

    fn answer(ask: Ask) -> Result<Written, String> {
        let written = write(ask);
        comemo::evict(0);
        written
    }
}

/// An error, and not a PDF in other faces, if it wants a font it was not
/// given.
fn write(ask: Ask) -> Result<Written, String> {
    let shelf = Shelf::new(&ask.catalog).map_err(|e| format!("{e:#}"))?;
    for File { name, data } in ask.fonts {
        shelf.give(&name, data);
    }
    let layout = Typesetter::shelved(shelf)
        .with_today(Some(ask.today))
        .lay_out(&ask.words, Path::new("."))
        .map_err(|e| format!("{e:#}"))?;
    if layout.short() {
        return Err("a font it is set in is missing".into());
    }
    layout.pdf().map(Written).map_err(|e| format!("{e:#}"))
}

/// Bytes as base64: JSON has none of its own.
mod bytes {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(data: &[u8], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&STANDARD.encode(data))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(from)?;
        STANDARD.decode(text).map_err(D::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flower_plugin::Interface;

    const SOURCE: &str = "# One\n\nWords, *some* **strong**, and `code`.\n";
    const TODAY: (i32, u8, u8) = (2026, 12, 30);

    fn words() -> Words {
        let tree = twig::Document::parse(SOURCE.as_bytes(), twig_markdown::format());
        let tree = tree.expect("a tree");
        twig_export::render_words(tree, SOURCE, &Default::default()).expect("words")
    }

    fn shelf() -> Shelf {
        let files = twig_export::fonts::embedded();
        let catalog = twig_export::fonts::catalog(files.iter().map(|(n, d)| (n.as_str(), &d[..])));
        let shelf = Shelf::new(&catalog).expect("a shelf");
        for (name, data) in files {
            shelf.give(&name, data);
        }
        shelf
    }

    #[test]
    fn a_pdf_asked_of_the_module_is_the_one_written_here() {
        let shelf = shelf();
        let here = Typesetter::shelved(shelf.clone())
            .with_today(Some(TODAY))
            .lay_out(&words(), Path::new("."))
            .and_then(|l| l.pdf())
            .expect("a pdf");
        assert!(here.starts_with(b"%PDF"));
        let ask = Ask::new(words(), &shelf, TODAY);
        assert!(Pdf::answer(ask) == Ok(Written(here)));
    }

    #[test]
    fn a_pdf_is_not_written_without_its_fonts() {
        let files = twig_export::fonts::embedded();
        let catalog = twig_export::fonts::catalog(files.iter().map(|(n, d)| (n.as_str(), &d[..])));
        let ask = Ask::new(words(), &Shelf::new(&catalog).expect("a shelf"), TODAY);
        assert!(Pdf::answer(ask).is_err());
    }
}
