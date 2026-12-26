//! Random editing: long walks of the keys a writer presses, over documents
//! that hold a little of everything, with what must stand after every one.
//!
//! The walks are seeded, so a run is the same run every time and a failure
//! prints the seed and every step that led to it. `FLOWER_WALKS=20000 forge
//! test -p flower-doc random_edits` walks further than the gate does.

use super::*;

/// How many walks each test takes, unless `FLOWER_WALKS` says.
const WALKS: u64 = 500;
const STEPS: usize = 25;

const DOCS: &[&str] = &[
    "# Title\n\nThe **quick** brown _fox_ jumps.\n\n- a **b**\n- c\n  - d\n\n1. x\n2. y\n",
    "para one\n\n> quote **bold** text\n> more `code\n> here` too\n\ntail **end**\n",
    "text[^1] ***both***\n\n[^1]: the *note*\n\n<!-- c -->\n\nafter\n",
    "a\n\n| x | **y** |\n|---|---|\n| 1 | 2 |\n\ntail *it* é\n",
    "```\ncode\n```\n\n**bold *nest* x** end\n\n![alt](p.png)\n\nlast\n",
    "see [a] and [b][] [q] é\n\n[a]: /a\n\n> [q]: /q\n\n{data-line-height=\"2\"}\nspaced ***out***\n\n[b]: /b\n",
    "one $x^2$ é\n\n$$\ny\n$$\n\n<div data-align=\"center\">\n\nmid\n\n</div>\n\n---\n\nend\n",
];

const TYPED: &[&str] = &[
    "x",
    "é",
    "👩‍👧",
    " ",
    "\n",
    "\n\n",
    "**",
    "*",
    "`",
    "#",
    "> ",
    "- ",
    "[",
    "]",
    "|",
    "<",
    ":",
    "$",
];

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
}

/// What a walk has done, printed if it panics, whoever panicked.
struct Trail {
    seed: u64,
    steps: Vec<String>,
}

impl Drop for Trail {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("walk {}:\n  {}", self.seed, self.steps.join("\n  "));
        }
    }
}

/// The map `d` should have: a fresh build of its source, as `d` parses and
/// flows it, under the line it reveals.
fn fresh(d: &Doc, format: Format) -> wysiwyg::VisualMap {
    let mut ed =
        twig::Editor::new_with_flags(d.source.as_bytes(), format.twig(), parse_extensions(format))
            .unwrap();
    wysiwyg::build(
        &ed.nodes().unwrap(),
        &d.source,
        None,
        d.line_flow == LineFlow::Preserve,
        &wysiwyg::Surface::default(),
        d.reveal_line(),
    )
}

fn walk(format: Format, set_up: impl Fn(&mut Doc)) {
    let walks = std::env::var("FLOWER_WALKS")
        .ok()
        .map_or(WALKS, |n| n.parse().expect("FLOWER_WALKS is a number"));
    for seed in 0..walks {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let body = DOCS[seed as usize % DOCS.len()];
        let mut d = Doc::from_source(body.into(), format).unwrap();
        d.view = View::Wysiwyg;
        set_up(&mut d);
        d.build_visual_unwrapped();
        let mut trail = Trail {
            seed,
            steps: vec![format!("{format:?} {body:?}")],
        };
        for _ in 0..STEPS {
            // Every place the caret can rest is one it can be, and none is
            // inside a character: the next key slices the source there.
            let stops: Vec<usize> = (0..=d.source.len())
                .filter(|&o| d.vmap.is_stop(o))
                .collect();
            for &o in &stops {
                assert!(
                    d.source.is_char_boundary(o),
                    "stop {o} is in a character\n{:?}",
                    d.source
                );
            }
            if let Some(&at) = stops.get(rng.below(stops.len().max(1))) {
                d.place_caret(at, false);
            }
            let typed = TYPED[rng.below(TYPED.len())];
            let key = rng.below(8);
            trail.steps.push(format!(
                "{:?} caret {} key {key} {typed:?}",
                d.source, d.caret
            ));
            match key {
                0..=2 => d.insert(typed),
                3 => d.backspace(),
                4 => d.newline(),
                5 => d.delete_forward(),
                6 => {
                    let to = stops.get(rng.below(stops.len().max(1)));
                    d.place_caret(to.copied().unwrap_or(0), true);
                    d.insert(typed);
                }
                _ => d.edit(d.caret, d.caret, typed),
            }
            assert!(d.source.is_char_boundary(d.caret), "the caret's place");
            d.build_visual_unwrapped();
            if let Some(difference) = wysiwyg::map_difference(&d.vmap, &fresh(&d, format)) {
                panic!("not what a fresh build draws: {difference}\n{:?}", d.source);
            }
        }
        // And the whole of it can be taken back.
        while d.undo() {}
        assert_eq!(d.source, body, "undone to the start");
    }
}

#[test]
fn markdown() {
    walk(Format::Markdown, |_| {});
}

#[test]
fn markdown_with_its_line_breaks_kept() {
    walk(Format::Markdown, |d| d.set_line_flow(LineFlow::Preserve));
}

#[test]
fn markdown_with_the_carets_line_revealed() {
    walk(Format::Markdown, |d| d.set_markup_mode(MarkupMode::Full));
}

#[test]
fn djot() {
    walk(Format::Djot, |_| {});
}

// ── what the walks found ─────────────────────────────────────────────────

/// `d`'s map against a fresh one, after `key`.
#[track_caller]
fn redraws(format: Format, body: &str, caret: usize, key: impl FnOnce(&mut Doc)) -> Doc {
    let mut d = Doc::from_source(body.into(), format).unwrap();
    d.view = View::Wysiwyg;
    d.build_visual_unwrapped();
    d.caret = caret;
    key(&mut d);
    d.build_visual_unwrapped();
    wysiwyg::assert_maps_eq(&d.vmap, &fresh(&d, format), &format!("{:?}", d.source));
    d
}

/// Where the drawn `ch` stands in the source.
fn src_of(d: &Doc, ch: char) -> usize {
    let mut glyphs = d.vmap.rows.iter().flat_map(|r| &r.glyphs);
    glyphs.find(|g| g.ch == ch && g.stop).expect("drawn").src
}

#[test]
fn a_code_span_over_two_quoted_lines_stands_on_its_own_bytes() {
    // The `>` that opens the second line is not in the span's text, so all of
    // it past the break stood a byte early: Right went into the `é`, and Enter
    // there panicked.
    for body in [
        "> a `c\n>é d` e\n",
        "- x `c\n  é d` e\n",
        "> x `c\n> > d` é\n",
    ] {
        let mut d = redraws(Format::Markdown, body, 0, |_| {});
        assert_eq!(src_of(&d, 'é'), body.find('é').unwrap(), "{body:?}");
        assert_eq!(src_of(&d, 'd'), body.find('d').unwrap(), "{body:?}");
        for at in walk_right(&mut d) {
            assert!(body.is_char_boundary(at), "{at} in {body:?}");
            let mut d = redraws(Format::Markdown, body, at, |_| {});
            d.newline();
        }
    }
}

#[test]
fn a_djot_code_block_stands_on_its_own_bytes() {
    // twig's content span takes in the code's last newline in Djot and not in
    // Markdown, and the line too many sent every line to the block's start: a
    // letter typed in the code went into the fence.
    for format in [Format::Djot, Format::Markdown] {
        for (body, typed) in [
            ("```\nab\n```\n", "```\naXb\n```\n"),
            ("> ```\n> ab\n> ```\n", "> ```\n> aXb\n> ```\n"),
            ("```\n\nab\n\n```\n", "```\n\naXb\n\n```\n"),
        ] {
            let mut d = redraws(format, body, 0, |_| {});
            assert_eq!(
                src_of(&d, 'b'),
                body.find('b').unwrap(),
                "{format:?} {body:?}"
            );
            d.place_caret(body.find('b').unwrap(), false);
            d.insert("X");
            assert_eq!(d.source, typed, "{format:?}");
        }
    }
}

#[test]
fn a_djot_code_span_nothing_closes_ends_at_its_last_character() {
    let mut d = redraws(Format::Djot, "a `b👩\n", 0, |_| {});
    assert!(d.vmap.rows[0].mark_ends.is_empty());
    d.place_caret(d.source.len() - 1, false);
    d.insert(" ");
    assert_eq!(d.source, "a `b👩 \n");
    // Two backticks do not close one: they are its last characters.
    let mut d = redraws(Format::Djot, "a `b``\n", 0, |_| {});
    assert!(d.vmap.rows[0].mark_ends.is_empty());
    d.place_caret(d.source.len() - 1, false);
    d.insert(" ");
    assert_eq!(d.source, "a `b`` \n");
}

#[test]
fn a_djot_code_span_nothing_closes_keeps_its_fence_when_it_empties() {
    let mut d = redraws(Format::Djot, "a `b\n", 0, |_| {});
    d.place_caret(4, false);
    d.backspace();
    assert_eq!(d.source, "a `\n");
}

#[test]
fn a_link_is_prose_again_when_its_definition_goes() {
    let body = "see [a] é\n\nmid\n\n[a]: /a\n";
    let d = redraws(Format::Markdown, body, 0, |d| {
        let at = d.source.find("[a]:").unwrap();
        d.edit(at, d.source.len(), "");
    });
    assert_eq!(drawn_rows(&d)[0], "see [a] é");
}

#[test]
fn a_djot_attribute_taken_away_takes_its_line_height() {
    let body = "{data-line-height=\"2\"}\nspaced\n\nend\n";
    let d = redraws(Format::Djot, body, 0, |d| {
        let at = d.source.find("spaced").unwrap();
        d.edit(0, at, "");
    });
    assert_eq!(d.vmap.rows[0].line_height, None);
}

#[test]
fn a_letter_typed_leaves_the_blank_line_below_a_home() {
    let kept = |d: &mut Doc| {
        d.set_line_flow(LineFlow::Preserve);
        d.build_visual_unwrapped();
        d.insert("x");
    };
    let d = redraws(Format::Djot, "one\n\ntwo\n", 3, kept);
    assert!(d.vmap.is_stop(5), "the blank line under {:?}", d.source);
}

#[test]
fn a_picture_typed_against_is_a_paragraph_to_its_gaps() {
    let body = "a\n\n![alt](p.png)\n\nb\n";
    redraws(Format::Markdown, body, 3, |d| d.edit(3, 3, "x"));
}

#[test]
fn a_nested_marks_end_is_not_a_home_on_the_next_item() {
    let d = redraws(Format::Markdown, "- ***a***\n- b\n", 0, |_| {});
    assert!(d.vmap.rows[1].mark_ends.is_empty());
}

#[test]
fn an_empty_heading_in_a_quote_has_its_home_past_the_hashes() {
    let mut d = redraws(Format::Markdown, "> # \n>\n> b\n", 0, |_| {});
    d.place_caret(4, false);
    d.insert("T");
    assert_eq!(d.source, "> # T\n>\n> b\n");
}
