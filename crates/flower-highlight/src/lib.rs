//! Code highlighted, as something a page can fetch what does it
//! ([`flower_plugin`]).
//!
//! The editor and Typst both highlight a fenced block with syntect, each in
//! its own way: the editor by the [`Token`] a frontend has a colour for, Typst
//! in its theme's colours. A page with no code in it wants neither, so
//! [`Highlight`] has both in a module of its own, which runs on the grammars
//! the page fetches beside it (`twig_export::fonts::SYNTAXES`), given once
//! ([`prepare`]). After that [`tokens`] and [`pieces`] are what the editor and
//! Typst are each to call.
//!
//! The page has this crate too, without its feature `highlight`: what it asks
//! with, and not the highlighting.

use std::ops::Range;

use flower_doc::Token;
use flower_doc::syntax::LineTokens;
use serde::{Deserialize, Serialize};
use twig_export::fonts::RawPiece;

/// The highlighting: lines of code to what each run of them is.
pub struct Highlight;

#[derive(Serialize, Deserialize)]
pub enum Ask {
    /// To highlight with these grammars from here on, as syntect dumps a set
    /// made for lines with their terminators.
    Prepare(#[serde(with = "flower_plugin::bytes")] Vec<u8>),
    /// For the editor.
    Tokens(Code),
    /// For Typst.
    Pieces(Code),
}

/// Lines of code, without their terminators, in the language `lang`.
#[derive(Serialize, Deserialize)]
pub struct Code {
    lang: String,
    lines: Vec<String>,
}

/// Ranges of a line, each with its token's place in [`Token::ALL`].
type Line = Vec<(Range<usize>, usize)>;

/// What each is asked for; `None` in a language no grammar is for.
#[derive(Serialize, Deserialize)]
pub enum Answer {
    Prepared,
    Tokens(Option<Vec<Line>>),
    Pieces(Option<Vec<Vec<RawPiece>>>),
}

impl flower_plugin::Interface for Highlight {
    const NAME: &'static str = "highlight";
    type Ask = Ask;
    type Answer = Answer;

    #[cfg(not(feature = "highlight"))]
    fn answer(_: Ask) -> Result<Answer, String> {
        Err("this build does not highlight code".into())
    }

    #[cfg(feature = "highlight")]
    fn answer(ask: Ask) -> Result<Answer, String> {
        here::answer(ask)
    }
}

/// Give the module, which is here ([`flower_plugin::ready`]), its grammars:
/// whether they are ones.
pub fn prepare(grammars: Vec<u8>) -> bool {
    matches!(ask(Ask::Prepare(grammars)), Some(Answer::Prepared))
}

/// `lines` of code in `lang` as the editor colours them, by the module: what
/// [`flower_doc::syntax::supply`] is given.
pub fn tokens(lang: &str, lines: &[&str]) -> Option<Vec<LineTokens>> {
    let Some(Answer::Tokens(Some(lines))) = ask(Ask::Tokens(Code::new(lang, lines))) else {
        return None;
    };
    let line = |line: Line| {
        line.into_iter()
            .filter_map(|(range, token)| Some((range, *Token::ALL.get(token)?)))
            .collect()
    };
    Some(lines.into_iter().map(line).collect())
}

/// `lines` of code in `lang` as Typst colours them, by the module: what
/// `twig_export::fonts::Shelf::highlight_by` is given.
pub fn pieces(lang: &str, lines: &[&str]) -> Option<Vec<Vec<RawPiece>>> {
    match ask(Ask::Pieces(Code::new(lang, lines))) {
        Some(Answer::Pieces(pieces)) => pieces,
        _ => None,
    }
}

fn ask(ask: Ask) -> Option<Answer> {
    flower_plugin::call::<Highlight>(ask)?.ok()
}

impl Code {
    fn new(lang: &str, lines: &[&str]) -> Self {
        Code {
            lang: lang.to_owned(),
            lines: lines.iter().map(|&l| l.to_owned()).collect(),
        }
    }
}

#[cfg(feature = "highlight")]
mod here {
    use std::sync::OnceLock;

    use flower_doc::syntax::Grammars;
    use twig_export::fonts::RawSyntax;

    use super::{Answer, Ask, Code};

    /// The grammars, as each of the two reads them.
    static GRAMMARS: OnceLock<(Grammars, RawSyntax)> = OnceLock::new();

    pub fn answer(ask: Ask) -> Result<Answer, String> {
        let grammars = || GRAMMARS.get().ok_or("it has no grammars");
        Ok(match ask {
            Ask::Prepare(dump) => {
                let read = || Some((Grammars::from_dump(&dump)?, RawSyntax::from_dump(&dump)?));
                if GRAMMARS.get().is_none() {
                    let _ = GRAMMARS.set(read().ok_or("they are no grammars")?);
                }
                Answer::Prepared
            }
            Ask::Tokens(Code { lang, lines }) => {
                let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
                let tokens = grammars()?.0.highlight(&lang, &lines);
                Answer::Tokens(tokens.map(|lines| {
                    let line = |line: Vec<_>| {
                        line.into_iter()
                            .map(|(range, token): (_, flower_doc::Token)| (range, token.index()))
                            .collect()
                    };
                    lines.into_iter().map(line).collect()
                }))
            }
            Ask::Pieces(Code { lang, lines }) => {
                let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
                Answer::Pieces(grammars()?.1.highlight(&lang, &lines))
            }
        })
    }
}

#[cfg(all(test, feature = "highlight"))]
mod tests {
    use super::*;

    #[test]
    fn code_is_highlighted_as_it_is_with_syntect_compiled_in() {
        let lines = ["fn main() {", "", "    let s = \"caf\u{e9}\"; // x"];
        assert!(!prepare(b"no grammars".to_vec()));
        assert!(tokens("rust", &lines).is_none());

        assert!(prepare(RawSyntax::embedded().to_dump()));
        let there = tokens("rust", &lines);
        assert!(there.is_some());
        assert_eq!(there, flower_doc::syntax::highlight("rust", &lines));
        for lang in ["rust", "typ"] {
            let there = pieces(lang, &lines);
            assert!(there.is_some());
            assert_eq!(there, RawSyntax::embedded().highlight(lang, &lines));
        }
        assert!(tokens("no-such-language", &lines).is_none());
        assert!(pieces("no-such-language", &lines).is_none());
    }

    use twig_export::fonts::RawSyntax;
}
