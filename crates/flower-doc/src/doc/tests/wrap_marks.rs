use super::*;

// ── marks realised onto typed text, in every spelling ─────────────────────
//
// A mark armed at a bare caret is wrapped around the first character typed,
// and the caret comes to rest inside the new run so the next character
// carries on in it. Where the caret lands is read off the run twig wrote, and
// a run whose closing delimiter is longer than its opening one (`<u>`…`</u>`,
// `<strong>`…`</strong>`) must not put it one byte inside the closing tag:
// `x` then `y` under ⌘U would write `<u>x<y/u>`.

const KINDS: [InlineKind; 8] = [
    InlineKind::Strong,
    InlineKind::Emph,
    InlineKind::Verbatim,
    InlineKind::Mark,
    InlineKind::Superscript,
    InlineKind::Subscript,
    InlineKind::Insert,
    InlineKind::Delete,
];

/// Each format flower edits inline marks in, with a body holding `a 7` (a digit, which no tag name spells).
const FORMATS: [(&str, &str); 3] = [("md", "a 7\n"), ("dj", "a 7\n"), ("html", "<p>a 7</p>\n")];

fn doc_ext(view: View, ext: &str, body: &str) -> Doc {
    let p = fixture_path(&format!("wrap.{ext}"));
    std::fs::write(&p, body).unwrap();
    let mut d = Doc::open(p).unwrap();
    d.view = view;
    if view == View::Wysiwyg {
        d.build_visual(80);
    }
    d
}

/// Every (view, format, kind) the format can spell, with a fresh document.
fn cases() -> Vec<(String, Doc, InlineKind)> {
    let mut out = Vec::new();
    for (view, vtag) in VIEWS {
        for (ext, body) in FORMATS {
            for kind in KINDS {
                let d = doc_ext(view, ext, body);
                if d.supports(Gesture::ToggleInline(kind)) {
                    out.push((format!("{vtag} .{ext} {kind:?}"), d, kind));
                }
            }
        }
    }
    out
}

/// Whether the character `text` begins at stands in a `kind` mark.
fn marked(d: &mut Doc, text: &str, kind: InlineKind) -> bool {
    let at = d.source.find(text).expect("text in source");
    d.marks_at(at).into_iter().any(|(k, _)| k == kind)
}

/// The caret just after the `a ` of the body.
fn after_a(d: &Doc) -> usize {
    d.source.find("a 7").unwrap() + 2
}

#[test]
fn typing_after_arming_a_mark_stays_inside_it() {
    for (tag, mut d, kind) in cases() {
        d.caret = after_a(&d);
        d.toggle(kind);
        for ch in ["x", "y", "z"] {
            d.insert(ch);
        }
        assert!(
            d.source.contains("xyz"),
            "{tag}: the typed text was split: {:?}",
            d.source
        );
        assert!(marked(&mut d, "xyz", kind), "{tag}: {:?}", d.source);
        assert!(marked(&mut d, "z", kind), "{tag}: {:?}", d.source);
        assert!(!marked(&mut d, "7", kind), "{tag}: {:?}", d.source);
    }
}

#[test]
fn several_characters_typed_at_once_after_arming_a_mark() {
    for (tag, mut d, kind) in cases() {
        d.caret = after_a(&d);
        d.toggle(kind);
        d.insert("xy");
        d.insert("zw");
        assert!(d.source.contains("xyzw"), "{tag}: {:?}", d.source);
        assert!(marked(&mut d, "w", kind), "{tag}: {:?}", d.source);
    }
}

#[test]
fn arming_a_mark_twice_types_plain_text() {
    // An armed mark toggled off again before typing is no mark at all.
    for (tag, mut d, kind) in cases() {
        let at = after_a(&d);
        let mut want = d.source.clone();
        want.insert(at, 'x');
        d.caret = at;
        d.toggle(kind);
        d.toggle(kind);
        d.insert("x");
        assert_eq!(d.source, want, "{tag}");
    }
}

#[test]
fn toggling_the_mark_off_mid_typing_continues_unmarked() {
    for (tag, mut d, kind) in cases() {
        d.caret = after_a(&d);
        d.toggle(kind);
        d.insert("x");
        d.insert("y");
        d.toggle(kind);
        d.insert("q");
        assert!(d.source.contains("xy"), "{tag}: {:?}", d.source);
        assert!(marked(&mut d, "xy", kind), "{tag}: {:?}", d.source);
        assert!(marked(&mut d, "y", kind), "{tag}: {:?}", d.source);
        assert!(!marked(&mut d, "q", kind), "{tag}: {:?}", d.source);
        // `q` follows the closed run, not the middle of its closing delimiter.
        let q = d.source.find('q').unwrap();
        let y = d.source.find('y').unwrap();
        assert!(q > y, "{tag}: {:?}", d.source);
        assert!(d.source[q + 1..].starts_with('7'), "{tag}: {:?}", d.source);
    }
}

#[test]
fn a_mark_over_a_selection_toggles_and_types_over() {
    // The non-empty case: select `7` and mark it; a second toggle restores the
    // text exactly. Then, in the rendered view, select the run's text and type
    // over it: the run gives way and its marks carry on into the new text —
    // the other door into the same wrapping.
    for (tag, mut d, kind) in cases() {
        let before = d.source.clone();
        let b = d.source.find("a 7").unwrap() + 2;
        d.anchor = Some(b);
        d.caret = b + 1;
        d.toggle(kind);
        assert!(marked(&mut d, "7", kind), "{tag}: {:?}", d.source);
        d.toggle(kind);
        assert_eq!(d.source, before, "{tag}: a second toggle undoes the first");
        d.toggle(kind);
        if d.view != View::Wysiwyg {
            continue;
        }
        let b = d.source.rfind('7').unwrap();
        d.anchor = Some(b);
        d.caret = b + 1;
        d.insert("Q");
        d.insert("R");
        assert!(d.source.contains("QR"), "{tag}: {:?}", d.source);
        assert!(marked(&mut d, "QR", kind), "{tag}: {:?}", d.source);
        assert!(marked(&mut d, "R", kind), "{tag}: {:?}", d.source);
    }
}

#[test]
fn undo_takes_back_typing_into_an_armed_mark() {
    for (tag, mut d, kind) in cases() {
        let before = d.source.clone();
        d.caret = after_a(&d);
        d.toggle(kind);
        d.insert("x");
        d.insert("y");
        let typed = d.source.clone();
        for _ in 0..4 {
            if d.source == before {
                break;
            }
            assert!(d.undo(), "{tag}: undo refused at {:?}", d.source);
        }
        assert_eq!(d.source, before, "{tag}");
        while d.redo() {}
        assert_eq!(d.source, typed, "{tag}: redo restores the run");
    }
}
