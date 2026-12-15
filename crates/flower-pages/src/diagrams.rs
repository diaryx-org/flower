//! Mermaid fences, set as the diagrams they make, as the editor draws them.
//!
//! twig-export sets a fence as its code and knows no Mermaid. It does leave a
//! room under any block a host asks one for, and draws a picture in it
//! ([`crate::typeset::Supply`]), so a fence here is its code set as nothing
//! ([`hide`]) over a room its diagram is drawn in. The room is an object set
//! from the fence's bytes: a press on the diagram is a press in the fence,
//! and the caret there has the code set again, to edit. A fence that does not
//! parse stays its code.

use std::ops::Range;

use flower_doc::Doc;
use flower_doc_editor::{MAX_DIAGRAM, diagram_file};
use twig_export::pdf::{Glyph, OBJECT};

use crate::typeset::Supply;

/// A CSS pixel, in points.
const POINT: f32 = 0.75;

/// What diagrams are set on.
#[derive(Clone, Copy, Debug)]
pub struct Ground {
    /// The text's width and the most a diagram may be tall, in points.
    pub width: f32,
    pub tallest: f32,
    /// How much larger than its natural size a diagram is drawn.
    pub zoom: f32,
    pub dark: bool,
}

/// Put `d`'s diagrams in `supply`: a room and a drawing for each Mermaid
/// fence but the one `caret` is in, if one is given.
pub fn supply(d: &mut Doc, supply: &mut Supply, ground: Ground, caret: Option<usize>) {
    // Asked after every event: a document with no diagram is not walked.
    let named = |w: &[u8]| w.eq_ignore_ascii_case(b"mermaid");
    if !d.source.as_bytes().windows(7).any(named) {
        return;
    }
    let fences = d.fences("mermaid");
    let edited = caret.and_then(|c| {
        let f = fences
            .iter()
            .find(|f| (f.span.start..=f.span.end).contains(&c))?;
        Some(f.code.trim())
    });
    for f in &fences {
        let code = f.code.trim();
        // Code is hidden by what it says, so a fence that says what the one
        // being edited does is shown with it.
        if edited == Some(code) {
            continue;
        }
        let Some(svg) = diagram_file(&f.code, ground.dark) else {
            continue;
        };
        let (w, h) = svg.size;
        let natural = POINT * ground.zoom;
        let widest = ground.width.min(MAX_DIAGRAM * natural);
        let scale = natural
            .min(widest / w.max(1.0))
            .min(ground.tallest / h.max(1.0));
        supply.rooms.insert(f.span.start, h * scale);
        supply.drawings.insert(f.span.start, svg.file.clone());
        supply.hidden.insert(code.to_owned());
    }
}

/// The Typst that sets the code `supply` hides as nothing, to stand in a
/// document's preamble: after the template, so ahead of the box it draws
/// code in.
pub fn hide(supply: &Supply) -> Option<String> {
    if supply.hidden.is_empty() {
        return None;
    }
    let codes: String = supply
        .hidden
        .iter()
        .map(|c| format!("\"{}\",", c.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect();
    Some(format!(
        "#show raw.where(block: true): it => if it.lang != none and lower(it.lang) == \"mermaid\" \
         and it.text.trim() in ({codes}) {{ none }} else {{ it }}\n"
    ))
}

/// A diagram's glyph, of a page set from `source`, as set from its fence's
/// code alone: twig-export sets it from the whole fence, whose first and
/// last bytes are the fence's marks, where no caret stands, so a press on it
/// or a move by line into it would land in the text beside it. Any other
/// glyph is left as it is.
pub fn enter(source: &str, g: &mut Glyph) {
    if g.text != OBJECT {
        return;
    }
    if let Some(code) = g.source.as_ref().and_then(|span| code_of(source, span)) {
        g.source = Some(code);
    }
}

/// The bytes of the code in the Mermaid fence at `span`, if one is there:
/// from its first line's text, past a quote's marks, to its last line's end.
fn code_of(source: &str, span: &Range<usize>) -> Option<Range<usize>> {
    let info = flower_doc::wysiwyg::code_info_span(source, span.start)?;
    if !source
        .get(info.clone())?
        .trim()
        .eq_ignore_ascii_case("mermaid")
    {
        return None;
    }
    let body = source.get(info.end + 1..span.end)?;
    let bare = |line: &str| line.trim_start_matches(['>', ' ', '\t']).len();
    let body = body.trim_end();
    // The closing fence's line, unless the fence runs to the end unclosed.
    let code = match body.rsplit_once('\n') {
        Some((code, last)) if last[last.len() - bare(last)..].starts_with(['`', '~']) => code,
        _ => body,
    };
    let first = code.split('\n').next().unwrap_or_default();
    let start = info.end + 1 + first.len() - bare(first);
    Some(start..info.end + 1 + code.len())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Arc;

    use flower_doc::Format;

    use super::*;
    use crate::geometry::Geometry;
    use crate::pdf::{Paper, Sheet, Type};

    const SRC: &str = "Above.\n\n```mermaid\ngraph TD\n  A[\"one\"] --> B\n```\n\n\
                       > ```mermaid\n> graph TD\n>   C --> D\n> ```\n\nBelow.\n";

    const PAPER: Paper = Paper {
        width: 612.0,
        height: 792.0,
        margin: 72.0,
    };

    fn supplied(src: &str, width: f32, tallest: f32, caret: Option<usize>) -> Supply {
        let mut d = Doc::from_source(src.to_owned(), Format::Markdown).unwrap();
        let mut s = Supply::default();
        let ground = Ground {
            width,
            tallest,
            zoom: 1.0,
            dark: false,
        };
        supply(&mut d, &mut s, ground, caret);
        s
    }

    /// `src` set on paper in `template`, as its glyphs.
    fn set(src: &str, template: crate::Template, s: Supply) -> Geometry {
        let ty = Type {
            template,
            size: 12.0,
            dark: false,
        };
        let laid = crate::pdf::layout(
            src,
            Format::Markdown,
            None,
            &ty,
            Sheet::Paper(PAPER),
            Arc::new(s),
            &HashSet::new(),
        )
        .expect("the document sets");
        let pages: Vec<_> = laid
            .pages
            .into_iter()
            .map(|mut p| {
                p.glyphs.iter_mut().for_each(|g| enter(src, g));
                (p.height, p.glyphs)
            })
            .collect();
        Geometry::new(&pages, &[])
    }

    /// A fence is set as its diagram, an object of its bytes, between the
    /// text above and below it, with none of its code and no empty box left
    /// where the code was, in every template that boxes code.
    #[test]
    fn a_fence_is_set_as_its_diagram_alone() {
        for key in ["classic", "modern", "editorial"] {
            let template = crate::Template::parse(key).expect("a template");
            let s = supplied(SRC, 468.0, 648.0, None);
            assert_eq!(s.rooms.len(), 2, "a quoted fence too");
            let g = set(SRC, template, s.clone());
            let top = |w: &str| g.caret_box(SRC.find(w).unwrap(), SRC).unwrap();
            let start = SRC.find("```").unwrap();
            let code = SRC.find("graph TD").unwrap()..SRC.find("--> B").unwrap() + 5;
            let at = g.object(code.clone()).expect("the diagram is set");
            assert!((at.height - f64::from(s.rooms[&start])).abs() < 0.01);
            let above = top("Above");
            assert!(at.top > above.top);
            assert!(
                at.top - (above.top + above.height) < 30.0,
                "{key}: a gap over the diagram: {above:?} {at:?}"
            );
            assert!(top("Below").top > at.top + at.height);
            // A press on it is in the code, where a caret can stand.
            let (_, hit) = g.hit(0, at.x + 5.0, at.top + at.height / 2.0).unwrap();
            assert!((code.start..=code.end).contains(&hit), "{key}: {hit}");
            // And a quoted one, past the quote's marks.
            let quoted = SRC.rfind("graph TD").unwrap()..SRC.find("--> D").unwrap() + 5;
            assert!(g.object(quoted).is_some(), "{key}");
        }
    }

    /// The fence the caret is in is its code; the others stay diagrams. One
    /// that does not parse is its code, and other fences are left alone.
    #[test]
    fn a_fence_being_edited_or_unparsed_is_its_code() {
        let caret = SRC.find("A[").unwrap();
        let s = supplied(SRC, 468.0, 648.0, Some(caret));
        assert_eq!(s.rooms.len(), 1);
        assert!(!s.hidden.iter().any(|c| c.contains("one")));
        let bad = "```mermaid\ngraph LR\n  A -->\n```\n\n```text\nmermaid\n```\n";
        assert_eq!(supplied(bad, 468.0, 648.0, None), Supply::default());
    }

    /// A diagram is never wider than its column nor taller than its page.
    #[test]
    fn a_diagram_fits_its_ground() {
        let mut src = String::from("```mermaid\ngraph TD\n");
        for i in 0..40 {
            src.push_str(&format!("  N{i} --> N{}\n", i + 1));
        }
        src.push_str("```\n");
        let s = supplied(&src, 468.0, 648.0, None);
        assert!(s.rooms[&0] <= 648.0);
        let narrow = supplied(SRC, 20.0, 648.0, None);
        let wide = supplied(SRC, 468.0, 648.0, None);
        let at = SRC.find("```").unwrap();
        assert!(narrow.rooms[&at] < wide.rooms[&at]);
    }
}
