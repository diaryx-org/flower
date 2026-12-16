//! Formulas, set as the editor draws them.
//!
//! twig-export knows no TeX: it sets a formula as its TeX, as code, or as
//! the drawing a host gives for it ([`twig_export::Hooks::formula`]), on its
//! line's baseline, at the size and in the colour of the text it is in. The
//! drawings are found here, by where each formula starts. One that does not
//! parse stays its TeX, and so does the one the caret is in, to edit.

use flower_doc::Doc;

use crate::typeset::Supply;

/// Put `d`'s formulas in `supply`, drawn: all but the one `caret` is in, if
/// one is given.
pub fn supply(d: &mut Doc, supply: &mut Supply, caret: Option<usize>) {
    // Asked after every event: a document with no formula is not walked.
    if !d.source.contains('$') {
        return;
    }
    for f in d.formulas() {
        // Beside it, the caret is in the text.
        if caret.is_some_and(|c| f.span.start < c && c < f.span.end) {
            continue;
        }
        let Some(drawn) = flower_doc_editor::formula_file(&f.tex, f.display) else {
            continue;
        };
        supply.formulas.insert(
            f.span.start,
            twig_export::Formula {
                svg: drawn.file.clone(),
                width: drawn.width,
                height: drawn.height,
                depth: drawn.depth,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::ops::Range;
    use std::sync::Arc;

    use flower_doc::Format;

    use super::*;
    use crate::geometry::{Geometry, PageBox};
    use crate::pdf::{Paper, Sheet, Type};
    use crate::reflow::{How, Reflowed, lay_out};

    const SRC: &str = "Above $x^2$ it.\n\n$$\n\\frac{a}{b}\n$$\n\n\
                       > Quoted $y_1$, and a note[^n].\n\nBad $\\frac{$ here.\n\n\
                       [^n]: Of $z$ alone.\n";

    fn supplied(src: &str, caret: Option<usize>) -> Supply {
        let mut d = Doc::from_source(src.to_owned(), Format::Markdown).unwrap();
        let mut s = Supply::default();
        supply(&mut d, &mut s, caret);
        s
    }

    fn ty() -> Type {
        Type {
            template: crate::Template::parse("classic").expect("a template"),
            size: 12.0,
            dark: false,
        }
    }

    fn span(src: &str, of: &str) -> Range<usize> {
        let at = src.find(of).unwrap_or_else(|| panic!("{of:?}"));
        at..at + of.len()
    }

    fn reflowed(src: &str, caret: Option<usize>) -> Reflowed {
        let mut d = Doc::from_source(src.to_owned(), Format::Markdown).unwrap();
        let how = How {
            format: Format::Markdown,
            ty: ty(),
            width: 500.0,
            root: ".".into(),
            supply: Arc::new(supplied(src, caret)),
            notes: true,
        };
        let blocks = d.top_level();
        lay_out(src, &blocks, None, &[], &[], &how, &HashSet::new()).expect("it sets")
    }

    const DRAWN: [&str; 4] = ["$x^2$", "$$\n\\frac{a}{b}\n$$", "$y_1$", "$z$"];

    /// Each is found, in a quote and a note too, and one that does not
    /// parse, or that the caret is in, is not.
    #[test]
    fn formulas_are_drawn_but_the_one_being_edited() {
        let starts = |s: &Supply| s.formulas.keys().copied().collect::<Vec<_>>();
        let all: Vec<usize> = DRAWN.iter().map(|f| span(SRC, f).start).collect();
        assert_eq!(starts(&supplied(SRC, None)), all);
        let x = span(SRC, "$x^2$");
        for beside in [x.start, x.end] {
            assert_eq!(starts(&supplied(SRC, Some(beside))), all);
        }
        assert_eq!(starts(&supplied(SRC, Some(x.start + 1))), all[1..]);
        assert_eq!(supplied("It cost $5.\n", None), Supply::default());
    }

    /// On paper and reflowed, each is one object of its bytes, on the line
    /// it is in.
    #[test]
    fn formulas_are_set_on_paper_and_reflowed() {
        let laid = crate::pdf::layout(
            SRC,
            Format::Markdown,
            None,
            &ty(),
            Sheet::Paper(Paper {
                width: 612.0,
                height: 792.0,
                margin: 72.0,
            }),
            Arc::new(supplied(SRC, None)),
            &HashSet::new(),
        )
        .expect("the document sets");
        let pages: Vec<_> = laid
            .pages
            .into_iter()
            .map(|p| (p.height, p.glyphs))
            .collect();
        for (how, g) in [
            ("paper", Geometry::new(&pages, &[])),
            ("reflowed", reflowed(SRC, None).geometry),
        ] {
            let object = |of: &str| -> PageBox {
                g.object(span(SRC, of))
                    .unwrap_or_else(|| panic!("{how}: {of:?} is drawn"))
            };
            DRAWN
                .iter()
                .for_each(|f| assert!(object(f).width > 0.0, "{how}: {f:?}"));
            let text = |w: &str| g.caret_box(span(SRC, w).start, SRC).unwrap();
            let x = object("$x^2$");
            assert!((x.top - text("Above").top).abs() < 12.0, "{how}: its line");
            assert!(text("it.").x >= x.x + x.width, "{how}: the text goes on");
            assert!(object(DRAWN[1]).top > x.top + x.height, "{how}");
            assert!(g.object(span(SRC, "$\\frac{$")).is_none(), "{how}");
        }
    }

    /// The caret going into a formula sets it as its TeX, with the caret
    /// where it is in it, though nothing in the source changed.
    #[test]
    fn a_formula_being_edited_is_its_tex() {
        let x = span(SRC, "$x^2$");
        assert!(reflowed(SRC, None).geometry.object(x.clone()).is_some());
        let g = reflowed(SRC, Some(x.start + 2)).geometry;
        assert!(g.object(x.clone()).is_none());
        let (a, b) = (
            g.caret_box(x.start + 1, SRC).unwrap(),
            g.caret_box(x.start + 2, SRC).unwrap(),
        );
        assert!(b.x > a.x, "{a:?} {b:?}");
    }
}
