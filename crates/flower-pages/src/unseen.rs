//! What a template adds on paper that the reflowed view does not show: the
//! pages before the document's own (a title page, a contents) and after it,
//! or lines over its first block (an MLA paper's name, course and date).
//!
//! It is found by setting the document's opening on paper, and looking for
//! what was set from none of its text. Only the opening, so that it costs a
//! page or two however long the document; and only when something it turns
//! on changes ([`Probe`]), not at each key.

use std::collections::HashSet;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use flower_doc::{Format, TopBlock, TopKind};
use twig_export::pdf::{Glyph, Page};

use crate::pdf::{Paper, Sheet, Type};
use crate::typeset::Job;

/// What a template adds that the reflowed view does not show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unseen {
    /// The pages before the one the document's text begins on.
    pub before: usize,
    /// With no page before it, whether the first page has lines of the
    /// template's over the text.
    pub over: bool,
    /// The pages after the last with text on it.
    pub after: usize,
}

impl Unseen {
    /// What to say above the text, if anything.
    pub fn above(&self) -> Option<String> {
        match self.before {
            0 => self.over.then(|| "The template adds a heading here".into()),
            n => Some(pages(n)),
        }
    }

    /// What to say under it.
    pub fn below(&self) -> Option<String> {
        (self.after > 0).then(|| pages(self.after))
    }
}

fn pages(n: usize) -> String {
    match n {
        1 => "The template adds a page here".into(),
        n => format!("The template adds {n} pages here"),
    }
}

/// How much of the document is set, in bytes: whole blocks, up to this.
const OPENING: usize = 1500;
/// A first block longer than this (a file that is one element) is not set.
const MOST: usize = 20_000;

/// The opening of a document, to set.
#[derive(Clone, Debug)]
pub struct Probe {
    source: String,
    /// Its blocks that set something, in order.
    blocks: Vec<Range<usize>>,
    format: Format,
    path: PathBuf,
    ty: Type,
    paper: Paper,
    /// What decides the answer: the frontmatter and the first block, which
    /// a template may take for the title. The rest is any text.
    head: String,
    templates: u64,
}

/// Whether the two would be answered alike.
impl PartialEq for Probe {
    fn eq(&self, o: &Probe) -> bool {
        (&self.head, self.format, &self.path, &self.ty) == (&o.head, o.format, &o.path, &o.ty)
            && (self.paper, self.templates, self.blocks.len() > 1)
                == (o.paper, o.templates, o.blocks.len() > 1)
    }
}

impl Probe {
    /// The opening of `source`, whose top-level blocks are `blocks`, to be
    /// set in `ty` on `paper`. `None` if it has no text, or too long a
    /// first block.
    pub fn new(
        source: &str,
        blocks: &[TopBlock],
        format: Format,
        path: PathBuf,
        ty: Type,
        paper: Paper,
    ) -> Option<Probe> {
        let mut own = Vec::new();
        let mut size = 0;
        for b in blocks.iter().filter(|b| b.kind == TopKind::Block) {
            if own.len() > 1 && size + b.span.len() > OPENING {
                break;
            }
            size += b.span.len();
            if size > MOST {
                break;
            }
            own.push(b.span.clone());
        }
        // A page break last leaves an empty page, which is the document's.
        let breaks = |b: &Range<usize>| {
            let t = source.get(b.clone()).unwrap_or_default().trim_start();
            ["::page-break", "::: page-break", "<page-break", "<<<"]
                .iter()
                .any(|m| t.starts_with(m))
        };
        while own.last().is_some_and(breaks) {
            own.pop();
        }
        let first = own.first()?;
        Some(Probe {
            head: source.get(..first.end)?.to_owned(),
            source: source.get(..own.last()?.end)?.to_owned(),
            blocks: own,
            format,
            path,
            ty,
            paper,
            templates: crate::templates::revision(),
        })
    }

    /// Set it, and see. Nothing, if it will not set: the view it is asked
    /// for says so itself, or sets in another template.
    pub fn look(&self) -> Unseen {
        let job = Job {
            source: self.source.clone(),
            format: self.format,
            path: Some(self.path.clone()),
            ty: self.ty.clone(),
            sheet: Sheet::Paper(self.paper),
            supply: Arc::default(),
        };
        crate::typeset::layout(&job, &HashSet::new())
            .map(|laid| seen(&laid.pages, &self.blocks))
            .unwrap_or_default()
    }
}

/// What of `pages` was set from none of `blocks`.
fn seen(pages: &[Page], blocks: &[Range<usize>]) -> Unseen {
    let of = |g: &Glyph, b: &Range<usize>| g.source.as_ref().is_some_and(|s| b.contains(&s.start));
    let any = |g: &Glyph| blocks.iter().any(|b| of(g, b));
    let Some(last) = pages.iter().rposition(|p| p.glyphs.iter().any(any)) else {
        return Unseen::default();
    };
    // The page each block begins on, from the last back. A heading's words
    // may be set twice, in a contents before it and a running head after
    // it: its own are the last before the next block's.
    let mut first = last;
    for b in blocks.iter().rev() {
        let Some(at) = pages
            .iter()
            .flat_map(|p| &p.glyphs)
            .filter(|g| of(g, b))
            .filter_map(|g| Some(g.source.as_ref()?.start))
            .min()
        else {
            continue;
        };
        let begins = |p: &Page| {
            p.glyphs
                .iter()
                .any(|g| g.source.as_ref().is_some_and(|s| s.start == at))
        };
        if let Some(p) = pages[..=first].iter().rposition(begins) {
            first = p;
        }
    }
    // Lines of the template's above the text's first. A page's own running
    // head is one, so one alone is not told from it, and not counted.
    let page = &pages[first].glyphs;
    let top = page
        .iter()
        .filter(|g| any(g))
        .map(|g| g.baseline)
        .fold(f64::INFINITY, f64::min);
    let mut lines: Vec<f64> = page
        .iter()
        .filter(|g| !any(g) && !g.text.trim().is_empty() && g.baseline < top - 1.0)
        .map(|g| g.baseline)
        .collect();
    lines.sort_by(f64::total_cmp);
    lines.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    Unseen {
        before: first,
        over: lines.len() > 1,
        after: pages.len() - 1 - last,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(template: &str, source: &str) -> Unseen {
        let mut d = flower_doc::Doc::from_source(source.into(), Format::Markdown).unwrap();
        let blocks = d.top_level();
        let ty = Type {
            template: crate::Template::parse(template).unwrap(),
            size: 12.0,
            dark: false,
        };
        let paper = Paper {
            width: 612.0,
            height: 792.0,
            margin: 72.0,
        };
        Probe::new(source, &blocks, Format::Markdown, "a.md".into(), ty, paper)
            .map(|p| p.look())
            .unwrap_or_default()
    }

    const META: &str = "---\nauthor: Ada Lovelace\ninstructor: Professor Babbage\ncourse: English 101\ndate: 2026-12-21\n---\n\n";
    const TEXT: &str = "# The Loom\n\nA paragraph.\n\n## A section\n\nAnother.\n";

    #[test]
    fn a_title_page_is_a_page_before_the_text() {
        let u = look("apa", &format!("{META}{TEXT}"));
        assert_eq!((u.before, u.after), (1, 0));
        assert_eq!(u.above().unwrap(), "The template adds a page here");
        assert_eq!(u.below(), None);
    }

    #[test]
    fn lines_over_the_text_are_a_heading() {
        let u = look("mla", &format!("{META}{TEXT}"));
        assert_eq!((u.before, u.over, u.after), (0, true, 0));
    }

    /// Nor is a running head, or a document's own second page.
    #[test]
    fn a_document_alone_has_nothing_unseen() {
        let long = format!("{TEXT}\n::page-break\n\n{}\n", "Words. ".repeat(900));
        for template in ["classic", "modern", "editorial", "mla"] {
            for text in [TEXT, &long, "Just a paragraph.\n", "One.\n\n::page-break\n"] {
                assert_eq!(look(template, text), Unseen::default(), "{template}");
            }
        }
        assert_eq!(look("apa", ""), Unseen::default());
    }

    /// A contents repeats the headings' words, and a running head after
    /// them; neither is where the text begins.
    #[test]
    fn a_contents_is_not_the_text() {
        let g = |at: usize, baseline: f64| Glyph {
            x: 0.0,
            baseline,
            width: 5.0,
            ascent: 8.0,
            descent: 2.0,
            text: "a".into(),
            source: Some(at..at + 1),
        };
        let page = |glyphs| Page {
            width: 612.0,
            height: 792.0,
            glyphs,
        };
        let pages = [
            page(vec![]),
            page(vec![g(0, 100.0), g(20, 120.0)]),
            page(vec![g(0, 100.0), g(10, 120.0), g(20, 140.0), g(30, 160.0)]),
            page(vec![g(0, 40.0), g(35, 100.0)]),
            page(vec![]),
        ];
        let u = seen(&pages, &[0..9, 10..19, 20..29, 30..60]);
        assert_eq!((u.before, u.after), (2, 1));
    }

    /// Typing past the first block asks nothing again; a new title does.
    #[test]
    fn only_what_it_turns_on_sets_it_again() {
        let probe = |source: &str| {
            let mut d = flower_doc::Doc::from_source(source.into(), Format::Markdown).unwrap();
            let blocks = d.top_level();
            let (ty, paper) = crate::print::on_paper(&crate::Choices {
                template: crate::Template::default(),
                size: 16.0,
                zoom: 1.0,
                paper: (612.0, 792.0),
                paper_size: None,
            });
            Probe::new(source, &blocks, Format::Markdown, "a.md".into(), ty, paper).unwrap()
        };
        assert!(probe("# A\n\nb\n") == probe("# A\n\nbc\n\nd\n"));
        assert!(probe("# A\n\nb\n") != probe("# Ab\n\nb\n"));
        assert!(probe("---\nauthor: x\n---\n\n# A\n") != probe("# A\n"));
    }
}
