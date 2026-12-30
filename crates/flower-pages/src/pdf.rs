//! The document as a PDF, set by twig-export: what a host's Export as PDF
//! writes and Print prints, and the pages show (`pages.rs`).
//!
//! twig-export lays the document out with Typst, the typesetter Diaryx sets
//! every paged format with, so the PDF flower writes is the one the CLI and
//! the other apps write from the same source. The tree is the one the
//! editor reads (`flower_doc::parse_tree`, with flower's features), and
//! pictures resolve against the document's folder. The page is Typst's, not
//! the editor's: lines and pages break where Typst breaks them, and what
//! twig-export does not draw yet (math; of the presentation CSS in `style`,
//! all but `text-align`) is not on it. Underlines, strikethroughs,
//! highlights and alignment it draws as [`config`]'s rules ask. See
//! docs/proposals/what-you-see-is-what-twig-export-sets.md.
//!
//! Where it is set is `typeset.rs`'s: in this process, which reads the
//! system's fonts when it is first asked, and not again; or, in a template
//! not twig-export's own, wherever the host's [`crate::Elsewhere`] sets it.

use std::path::Path;
use std::sync::Arc;

use flower_doc::Format;
use twig_export::config::{Config, Rule};
use twig_export::style::Style;

use crate::typeset::{Job, Laid, Supply};

/// A sheet and its margin, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    pub width: f32,
    pub height: f32,
    pub margin: f32,
}

impl Paper {
    /// The width and height inside its margins.
    pub fn text(&self) -> (f32, f32) {
        let inside = |side: f32| (side - 2.0 * self.margin).max(1.0);
        (inside(self.width), inside(self.height))
    }
}

/// What a document is set on: a sheet of paper, or one page `width` points
/// wide and as tall as its text, for a view that reflows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sheet {
    Paper(Paper),
    Reflow { width: f32 },
}

/// How a document is set: the template, which decides how every element
/// looks; the body size, in points, which every style is relative to; and
/// whether the ink is light, for a dark ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    pub template: crate::Template,
    pub size: f32,
    pub dark: bool,
}

/// The document `source` in `format`, at `path` for its pictures, set in
/// `ty` on `paper`, as a PDF; its pictures where `supply` says, or, where
/// it says nothing, beside the document.
#[cfg(not(target_arch = "wasm32"))]
pub fn render(
    source: &str,
    format: Format,
    path: Option<&Path>,
    ty: &Type,
    paper: Paper,
    supply: Arc<Supply>,
) -> Result<Vec<u8>, String> {
    crate::typeset::pdf(&job(source, format, path, ty, Sheet::Paper(paper), supply))
}

/// The same document laid out once: as the PDF [`render`] writes, as SVG
/// pages, and as each page's glyphs with the bytes of the source each was
/// set from — what the page view draws, and draws the caret on.
pub fn layout(
    source: &str,
    format: Format,
    path: Option<&Path>,
    ty: &Type,
    sheet: Sheet,
    supply: Arc<Supply>,
    known: &std::collections::HashSet<u128>,
) -> Result<Laid, String> {
    crate::typeset::layout(&job(source, format, path, ty, sheet, supply), known)
}

fn job(
    source: &str,
    format: Format,
    path: Option<&Path>,
    ty: &Type,
    sheet: Sheet,
    supply: Arc<Supply>,
) -> Job {
    Job {
        source: source.to_owned(),
        format,
        path: path.map(Path::to_path_buf),
        ty: ty.clone(),
        sheet,
        supply,
    }
}

/// twig-export's defaults, in `ty`'s template, laid out on `sheet`. A sheet
/// of paper is given by its size, not a name, since Print's comes from the
/// print panel; its margins are the template's. Reflowed, a template that
/// sets only paper is Classic. The template is given the whole of the
/// document's frontmatter, as data: its title, its authors.
pub fn config(ty: &Type, sheet: Sheet) -> Config {
    let mut cfg = Config::default();
    let d = &mut cfg.document;
    let reflow = matches!(sheet, Sheet::Reflow { .. });
    let template = match crate::templates::entry(ty.template.key()) {
        Some(e) if reflow && !e.reflows => crate::templates::FALLBACK.to_owned(),
        _ => ty.template.key().to_owned(),
    };
    d.template = Some(template);
    d.template_meta = Some(vec!["*".into()]);
    // A template sets its own title from the frontmatter, or none.
    d.title_page = Some(String::new());
    d.size = Some(format!("{}pt", ty.size));
    d.dark = Some(ty.dark);
    d.paper = None;
    d.margin = None;
    d.font = None;
    match sheet {
        Sheet::Paper(paper) => {
            d.layout = Some("paged".into());
            d.page_width = Some(format!("{}pt", paper.width));
            d.page_height = Some(format!("{}pt", paper.height));
        }
        Sheet::Reflow { width } => {
            d.layout = Some("reflow".into());
            d.page_width = Some(format!("{width}pt"));
        }
    }
    // A run with nowhere to break that is wider than a line (a URL, a string
    // of punctuation) breaks where it must, rather than run off the page:
    // the text is whatever the writer typed, at whatever width.
    d.overflow_wrap = Some("break-word".into());
    // A footnote is called by the label it is written with, as the editor
    // shows it: in verse 1, `[^1a]` is `a`.
    d.footnote_labels = Some("written".into());
    cfg.rules = rules(ty.dark);
    cfg.rules.extend(page_breaks(reflow));
    cfg
}

/// The page break the editor writes (`Doc::insert_page_break`): a container
/// named `page-break`, or in djot, which names none, one of that class. On
/// paper it ends the page. Reflowed there is no page to end, and a second
/// one would be lost to the view, so it is a dashed line where it stands.
fn page_breaks(reflow: bool) -> Vec<Rule> {
    use twig_export::style::{Break, RawTypst};
    const LINE: &str = "#block(width: 100%, height: 0.5pt, \
                        stroke: (top: (paint: gray, thickness: 0.5pt, dash: \"dashed\")))";
    let style = |to: Break| {
        if reflow {
            Style {
                raw: Some(RawTypst {
                    before: Some(LINE.to_owned()),
                    ..RawTypst::default()
                }),
                ..Style::default()
            }
        } else {
            Style {
                break_before: Some(to),
                ..Style::default()
            }
        }
    };
    let spelled = ["container[name=page-break]", "container[class~=page-break]"];
    let mut rules: Vec<Rule> = spelled
        .iter()
        .map(|s| Rule {
            select: (*s).to_owned(),
            style: style(Break::Page),
        })
        .collect();
    // Typst refuses the whole document for a page break inside a block, and
    // takes a column break there, which where there is one column ends the
    // page. The later rule wins.
    if !reflow {
        for around in ["block_quote", "list_item", "task_list_item", "container"] {
            rules.extend(spelled.iter().map(|s| Rule {
                select: format!("{around} {s}"),
                style: style(Break::Column),
            }));
        }
    }
    rules
}

/// What flower draws that twig-export draws only when a rule asks: the
/// marks a run carries (underline, strikethrough, a highlight in its
/// colour, a superscript, a subscript), and a block's alignment, as flower
/// writes it (`text-align` in its `style`) and as flower 0.2 did (a `class`
/// token). The highlights are the editor's (`flower-doc-editor`'s
/// `--flower-mark` inks, which a test holds these to), in light ink or dark.
fn rules(dark: bool) -> Vec<Rule> {
    use twig_export::style::{Align, RawTypst};
    let rule = |select: &str, style: Style| Rule {
        select: select.to_owned(),
        style,
    };
    // A Typst function of the content, by name, defined once where it is
    // used: a call in markup takes its content block only by name.
    let wrap = |f: &str, define: Option<String>| Style {
        raw: Some(RawTypst {
            wrap: Some(f.to_owned()),
            preamble: define,
            ..RawTypst::default()
        }),
        ..Style::default()
    };
    let mut rules = vec![
        rule(
            "insert",
            Style {
                underline: Some(true),
                ..Style::default()
            },
        ),
        rule(
            "delete",
            Style {
                strike: Some(true),
                ..Style::default()
            },
        ),
        rule("superscript", wrap("super", None)),
        rule("subscript", wrap("sub", None)),
    ];
    // (name, light, dark), as `rgb`'s components; yellow is a plain mark's.
    let marks: [(&str, [u8; 3], [u8; 3]); 7] = [
        ("yellow", [255, 204, 0], [255, 214, 10]),
        ("red", [255, 59, 48], [255, 69, 58]),
        ("orange", [255, 149, 0], [255, 159, 10]),
        ("green", [52, 199, 89], [48, 209, 88]),
        ("blue", [0, 122, 255], [10, 132, 255]),
        ("purple", [175, 82, 222], [191, 90, 242]),
        ("brown", [162, 132, 94], [172, 142, 104]),
    ];
    for (name, light, ink) in marks {
        let [r, g, b] = if dark { ink } else { light };
        let select = match name {
            "yellow" => "mark".to_owned(),
            _ => format!("mark[data-color={name}]"),
        };
        let f = format!("flower-mark-{name}");
        let define = format!("#let {f} = highlight.with(fill: rgb({r}, {g}, {b}, 28%))");
        rules.push(rule(&select, wrap(&f, Some(define))));
    }
    // Justified is a paragraph's setting, not an alignment, in Typst.
    let justify = || {
        wrap(
            "flower-justify",
            Some("#let flower-justify(body) = { set par(justify: true); body }".to_owned()),
        )
    };
    let align = |a: Align| Style {
        align: Some(a),
        ..Style::default()
    };
    // The class first, so that where both are written, the `style` wins,
    // as the editor reads it (`flower_doc::Align::from_attrs`).
    rules.push(rule("*[class~=center]", align(Align::Center)));
    rules.push(rule("*[class~=right]", align(Align::Right)));
    rules.push(rule("*[class~=justify]", justify()));
    for spelling in ["text-align: ", "text-align:"] {
        for (name, style) in [
            ("center", align(Align::Center)),
            ("right", align(Align::Right)),
            ("left", align(Align::Left)),
            ("justify", justify()),
        ] {
            rules.push(rule(&format!("*[style*=\"{spelling}{name}\"]"), style));
        }
    }
    rules
}

#[cfg(test)]
mod tests {
    use super::*;

    const US_LETTER: Paper = Paper {
        width: 612.0,
        height: 792.0,
        margin: 72.0,
    };

    fn ty() -> Type {
        Type {
            template: crate::Template::default(),
            size: 12.0,
            dark: false,
        }
    }

    #[test]
    fn a_long_document_with_a_table_and_a_formula_sets() {
        let mut src = String::from(
            "# Printed\n\nEuler: $e^{i\\pi} + 1 = 0$, ==marked==.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n",
        );
        for i in 0..80 {
            src.push_str(&format!(
                "Paragraph {i} of a long document, to run onto more pages.\n\n"
            ));
        }
        let pdf = render(
            &src,
            Format::Markdown,
            None,
            &ty(),
            US_LETTER,
            Default::default(),
        )
        .expect("a pdf");
        assert!(pdf.starts_with(b"%PDF"), "not a PDF");
        if let Ok(out) = std::env::var("FLOWER_PDF_OUT") {
            std::fs::write(out, &pdf).unwrap();
        }
        assert!(pdf.len() > 5_000, "{} bytes", pdf.len());
    }

    /// A highlight is the same colour printed as it is in the editor: each of
    /// the seven inks, in light and in dark, against the stylesheet's.
    #[test]
    fn a_highlight_prints_in_the_editors_ink() {
        let css = flower_doc_editor::stylesheet(&Default::default());
        let (light, dark) = css
            .split_once("@media (prefers-color-scheme: dark)")
            .expect("a dark palette");
        for (dark, css) in [(false, light), (true, dark)] {
            let mut inks = 0;
            for rule in rules(dark) {
                let Some(define) = rule.style.raw.and_then(|raw| raw.preamble) else {
                    continue;
                };
                let Some((name, fill)) = define
                    .strip_prefix("#let flower-mark-")
                    .and_then(|d| d.split_once(" = highlight.with(fill: rgb("))
                else {
                    continue;
                };
                let rgb = fill.strip_suffix(", 28%))").expect("a wash at 28%");
                let ink = match name {
                    "yellow" => String::new(),
                    _ => format!("-{name}"),
                };
                let said = format!("--flower-mark{ink}: rgba({rgb}, 0.28);");
                assert!(css.contains(&said), "dark: {dark}, no `{said}`");
                inks += 1;
            }
            assert_eq!(inks, 7);
        }
    }

    /// A run longer than a line with nowhere to break stays on the page.
    #[test]
    fn a_run_too_long_for_a_line_stays_on_the_page() {
        let src = format!("This is a test{} and more words.\n", "!".repeat(300));
        let layout = layout(
            &src,
            Format::Markdown,
            None,
            &ty(),
            Sheet::Paper(US_LETTER),
            Default::default(),
            &Default::default(),
        )
        .expect("a layout");
        let pages = layout.pages.clone();
        let right = pages[0]
            .glyphs
            .iter()
            .map(|g| g.x + g.width)
            .fold(0.0, f64::max);
        assert!(right <= f64::from(US_LETTER.width), "a glyph at {right}");
    }

    fn pages(src: &str, format: Format, ty: &Type, sheet: Sheet) -> usize {
        layout(
            src,
            format,
            None,
            ty,
            sheet,
            Default::default(),
            &Default::default(),
        )
        .unwrap_or_else(|e| panic!("{src:?} in {:?}: {e}", ty.template))
        .pages
        .len()
    }

    /// Insert Page Break, in each format as the editor spells it there,
    /// ends the page, in every template; reflowed, it leaves the one page.
    #[test]
    fn a_page_break_ends_the_page() {
        for format in [
            Format::Markdown,
            Format::Djot,
            Format::Html,
            Format::Asciidoc,
        ] {
            let one = match format {
                Format::Html => "<p>one</p>\n",
                _ => "one\n",
            };
            let mut doc = flower_doc::Doc::from_source(one.into(), format).unwrap();
            doc.view = flower_doc::View::Wysiwyg;
            doc.caret = one.find("one").unwrap() + 3;
            doc.insert_page_break();
            doc.insert("two");
            assert_ne!(doc.source, one, "{format:?} has a page break");
            for name in twig_export::templates::NAMES {
                let ty = Type {
                    template: crate::Template::parse(name).unwrap(),
                    ..ty()
                };
                let on = |src: &str, sheet| pages(src, format, &ty, sheet);
                let paper = Sheet::Paper(US_LETTER);
                assert_eq!(
                    on(&doc.source, paper),
                    on(one, paper) + 1,
                    "{format:?} in {name}: {:?}",
                    doc.source
                );
                assert_eq!(on(&doc.source, Sheet::Reflow { width: 400.0 }), 1);
            }
        }
    }

    /// In a quote, a list or a fence too, where Typst takes no page break.
    #[test]
    fn a_page_break_inside_a_block_ends_the_page() {
        for src in [
            "> one\n>\n> ::page-break\n>\n> two\n",
            "- one\n\n  ::page-break\n\n  two\n",
            "1. - one\n\n     ::page-break\n\n     two\n",
            "- [ ] one\n\n  ::page-break\n\n  two\n",
            ":::note\none\n\n::page-break\n\ntwo\n:::\n",
        ] {
            let on = |sheet| pages(src, Format::Markdown, &ty(), sheet);
            assert_eq!(on(Sheet::Paper(US_LETTER)), 2, "{src:?}");
            assert_eq!(on(Sheet::Reflow { width: 400.0 }), 1, "{src:?}");
        }
    }

    #[test]
    fn the_sheet_is_the_paper_given_to_the_template() {
        let d = config(&ty(), Sheet::Paper(US_LETTER)).document;
        assert_eq!(d.template.as_deref(), Some("classic"));
        assert_eq!(d.layout.as_deref(), Some("paged"));
        assert_eq!(
            (d.page_width.as_deref(), d.page_height.as_deref()),
            (Some("612pt"), Some("792pt"))
        );
        assert_eq!(d.size.as_deref(), Some("12pt"));
        assert_eq!((d.paper, d.margin, d.font), (None, None, None));
    }

    /// Reflowed, in every template, a document is one page as wide as the
    /// view asks, light ink or dark.
    #[test]
    fn a_reflowed_document_is_one_page_in_every_template() {
        use crate::Template;
        let src = "# A title\n\nA paragraph, long enough to wrap, about nothing much at all.\n";
        for name in twig_export::templates::NAMES {
            let template = Template::parse(name).unwrap();
            for dark in [false, true] {
                let ty = Type {
                    template: template.clone(),
                    size: 12.0,
                    dark,
                };
                let set = layout(
                    src,
                    Format::Markdown,
                    None,
                    &ty,
                    Sheet::Reflow { width: 400.0 },
                    Default::default(),
                    &Default::default(),
                )
                .expect("a layout");
                let pages = set.pages.clone();
                assert_eq!(pages.len(), 1, "{template:?}");
                assert_eq!(pages[0].width, 400.0, "{template:?}");
            }
        }
    }

    /// What flower draws of a run and a block, Typst sets: an underline, a
    /// strikethrough, a highlight in its colour, and the three alignments,
    /// as flower writes each, in light ink and dark.
    #[test]
    fn marks_and_alignments_are_set() {
        let src = "An <u>underlined</u>, a ~~struck~~ and a ==marked== word.\n\n\
            <div style=\"text-align: center\">\n\nCentred.\n\n</div>\n\n\
            <div style=\"color: #c00; text-align:right\">\n\nRight.\n\n</div>\n\n\
            <div class=\"justify\">\n\nJustified.\n\n</div>\n";
        for dark in [false, true] {
            let ty = Type { dark, ..ty() };
            let cfg = config(&ty, Sheet::Reflow { width: 400.0 });
            let tree = flower_doc::parse_tree(src, Format::Markdown).unwrap();
            let typst = twig_export::render_parsed(tree, src, &cfg).unwrap().typst;
            for set in [
                "#underline[underlined]",
                "#strike[struck]",
                "#flower-mark-yellow[marked]",
                "#set align(center)",
                "#set align(right)",
                "#flower-justify[",
            ] {
                assert!(typst.contains(set), "no {set:?} in:\n{typst}");
            }
            layout(
                src,
                Format::Markdown,
                None,
                &ty,
                Sheet::Reflow { width: 400.0 },
                Default::default(),
                &Default::default(),
            )
            .expect("Typst sets it");
        }
    }

    #[test]
    fn a_picture_beside_the_document_is_found() {
        let dir = std::env::temp_dir().join(format!("flower-pdf-picture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("dot.svg"),
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><circle cx="5" cy="5" r="4"/></svg>"#,
        )
        .unwrap();
        let path = dir.join("note.md");
        let pdf = render(
            "A dot:\n\n![a dot](dot.svg)\n",
            Format::Markdown,
            Some(&path),
            &ty(),
            US_LETTER,
            Default::default(),
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(pdf.expect("the picture is found").starts_with(b"%PDF"));
    }
}
