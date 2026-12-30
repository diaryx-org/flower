//! A document's PDF, as something a page can fetch the writer of
//! ([`flower_plugin`]).
//!
//! Typst lays a document out and a second half of it writes the PDF. A page
//! needs the first to show anything and the second only when a person asks
//! for the file, so [`Pdf`] has both in a module of its own. It is told all
//! the page's own Typst was: the words, and the fonts they were set in. So it
//! sets the same pages. It fetches nothing: a font the page did without, for
//! the words inside an SVG, which the browser drew there, it asks for in its
//! answer ([`Written::Wants`]), to be asked again with it.
//!
//! The page has this crate too, without its feature `write`: what it asks
//! with, and not the writer.

use serde::{Deserialize, Serialize};
use twig_export::Words;
use twig_export::fonts::Shelf;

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

/// What became of a document asked for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Written {
    /// The PDF's bytes.
    Pdf(#[serde(with = "bytes")] Vec<u8>),
    /// Nothing: it is set in fonts it was not given, in these files of the
    /// catalogue's.
    Wants(Vec<String>),
}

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

    #[cfg(not(feature = "write"))]
    fn answer(_: Ask) -> Result<Written, String> {
        Err("this build does not write PDFs".into())
    }

    #[cfg(feature = "write")]
    fn answer(ask: Ask) -> Result<Written, String> {
        let written = write(ask);
        comemo::evict(0);
        written
    }
}

/// The fonts it wants, and not a PDF in other faces, if it was not given one.
#[cfg(feature = "write")]
fn write(ask: Ask) -> Result<Written, String> {
    let shelf = Shelf::new(&ask.catalog).map_err(|e| format!("{e:#}"))?;
    for File { name, data } in ask.fonts {
        shelf.give(&name, data);
    }
    let layout = twig_export::pdf::Typesetter::shelved(shelf)
        .with_today(Some(ask.today))
        .lay_out(&ask.words, std::path::Path::new("."));
    match layout {
        Ok(layout) if layout.short() => Err("a font it is set in is missing".into()),
        Ok(layout) => layout.pdf().map(Written::Pdf).map_err(|e| format!("{e:#}")),
        Err(e) => match e.downcast_ref::<twig_export::fonts::Missing>() {
            Some(missing) => Ok(Written::Wants(missing.0.clone())),
            None => Err(format!("{e:#}")),
        },
    }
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

#[cfg(all(test, feature = "write"))]
mod tests {
    use std::path::Path;

    use super::*;
    use flower_plugin::Interface;
    use twig_export::pdf::Typesetter;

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
        assert!(Pdf::answer(ask) == Ok(Written::Pdf(here)));
    }

    #[test]
    fn a_pdf_is_not_written_without_its_fonts() {
        let files = twig_export::fonts::embedded();
        let catalog = twig_export::fonts::catalog(files.iter().map(|(n, d)| (n.as_str(), &d[..])));
        let ask = Ask::new(words(), &Shelf::new(&catalog).expect("a shelf"), TODAY);
        assert!(matches!(Pdf::answer(ask), Ok(Written::Wants(files)) if !files.is_empty()));
    }
}
