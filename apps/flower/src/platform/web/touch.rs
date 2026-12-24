//! A finger and the keyboard.
//!
//! winit focuses the canvas as a finger comes down, and
//! the page's field takes the focus straight back (`field.rs`). On a phone
//! a field focused under a finger raises the keyboard, so every touch
//! would raise it, and a scroll be cut short by the window it shrinks. So a
//! finger that comes down while no keyboard is up leaves the keys with
//! the canvas, and the field takes them when the finger comes up where it
//! went down, on the document: a tap there is what asks for the keyboard,
//! as in a phone's own text view. That is done in `touchend`, the one
//! event Safari lets a page raise the keyboard from. While the keyboard
//! is up nothing changes: a scroll or a tool's press leaves it up. The
//! field having the focus does not say it is up (it is given the focus as
//! the page starts, which raises none), so that is read off the visual
//! viewport, which a keyboard shortens. With a keyboard of keys and a
//! screen that is touched, a scroll leaves the keys with the canvas, and
//! the next key brings them back (`field.rs`).

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::PointerEvent;

use super::field::{Field, page, typing};

/// A finger that moves further than this, in CSS pixels, is not a tap.
const SLOP: f64 = 10.0;

/// How long after a finger's last event, in milliseconds, a focus the canvas
/// takes is still that finger's: the mouse events a browser makes up after a
/// touch come within it.
const AFTER: f64 = 800.0;

#[derive(Default)]
struct Fingers {
    /// The fingers down, by their pointers' ids.
    down: Vec<i32>,
    /// The one finger down, while it may still be a tap.
    tap: Option<Tap>,
    /// The last finger came down while no keyboard was up, and has not
    /// asked for one since.
    quiet: bool,
    /// When a finger was last heard of, by the page's clock.
    last: f64,
}

struct Tap {
    id: i32,
    x: f64,
    y: f64,
    moved: bool,
    /// A menu or a dialog was open when it came down: the tap is its.
    open: bool,
}

thread_local! {
    static FINGERS: RefCell<Fingers> = RefCell::default();
}

fn now() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map_or(0.0, |p| p.now())
}

/// How much shorter than the window the visual viewport is, in CSS pixels,
/// when a keyboard is up: more than any bar a browser slides in.
const KEYBOARD: f64 = 120.0;

/// Whether an on-screen keyboard is up: the visual viewport is what it
/// leaves of the window.
fn keyboard_up() -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let number = |of: &JsValue, name: &str| {
        js_sys::Reflect::get(of, &name.into())
            .ok()
            .and_then(|v| v.as_f64())
    };
    let seen = js_sys::Reflect::get(&window, &"visualViewport".into())
        .ok()
        .filter(|v| v.is_object())
        .and_then(|v| number(&v, "height"));
    match (seen, number(&window, "innerHeight")) {
        (Some(seen), Some(whole)) => whole - seen > KEYBOARD,
        _ => false,
    }
}

thread_local! {
    /// Whether the field was given the keys by a hand: a tap on the
    /// document, or a key. Until then, and once it has let go of them, a
    /// page under a finger shows no caret.
    static ENGAGED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the caret is hidden: what points at the page is a finger, and
/// the field has not the keys by a hand's doing, so there is no keyboard
/// to type with. A phone's page opens so, and is so again once the
/// keyboard is put away.
pub fn idle() -> bool {
    crate::page::touch() && !ENGAGED.get()
}

/// The field took the keys by a hand's doing (`on`), or let go of them.
pub fn engage(on: bool) {
    if ENGAGED.replace(on) != on {
        super::later(|| {
            for page in crate::app::pages() {
                page.with_editor(|ed, _| ed.set_idle(idle()));
                page.window.request_redraw();
            }
        });
    }
}

thread_local! {
    /// How much of the canvas's foot a keyboard covers, in CSS pixels.
    static COVERED: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// How much of the page's foot an on-screen keyboard covers, in CSS pixels:
/// the page lays out above it ([`crate::page::Page::size`]). The page around
/// the canvas measures it (`index.html`).
pub fn covered() -> f64 {
    COVERED.get()
}

/// Read what the page says is covered; the pages are laid out again if it
/// has changed.
fn cover() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let now = js_sys::Reflect::get(&window, &"__flowerCovered".into())
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    if COVERED.replace(now) != now {
        super::later(|| {
            for page in crate::app::pages() {
                page.place();
                page.window.request_redraw();
            }
        });
    }
}

/// Whether a focus the canvas takes now is a finger's that came down while
/// no keyboard was up: the canvas keeps it, and none rises.
pub fn keeps_canvas() -> bool {
    FINGERS.with_borrow(|f| f.quiet && (!f.down.is_empty() || now() - f.last < AFTER))
}

/// Whether a tap at `y` that began with `open` is one on the document, which
/// asks for the keyboard.
fn on_document(y: f64, open: bool) -> bool {
    let Some(page) = page() else { return false };
    !open
        && !typing()
        && page.editor().is_some()
        && page.unit().is_none_or(|u| !u.is_open())
        && y >= crate::page::chrome_height()
}

/// Hear the page's fingers. Before winit does: its canvas takes the focus in
/// its own `pointerdown`, and what the field held is read first.
pub fn listen(field: &Rc<Field>) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let hear = |name: &str, f: Box<dyn FnMut(PointerEvent)>| {
        let f = Closure::<dyn FnMut(PointerEvent)>::new(f);
        let _ = window.add_event_listener_with_callback_and_bool(
            name,
            f.as_ref().unchecked_ref(),
            true,
        );
        f.forget();
    };
    // The field let go of the keys, and has not taken them straight back
    // (as it does from the canvas, `field.rs`): the keyboard was put away.
    let left = field.clone();
    let blurred = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
        let field = left.clone();
        super::later(move || {
            if !field.has_focus() {
                engage(false);
            }
        });
    });
    field.on_blur(blurred.as_ref().unchecked_ref());
    blurred.forget();
    // A keyboard came up or went down over the page.
    cover();
    let covered = Closure::<dyn FnMut(web_sys::Event)>::new(|_| cover());
    let _ =
        window.add_event_listener_with_callback("flower-covered", covered.as_ref().unchecked_ref());
    covered.forget();
    let finger = |e: &PointerEvent| e.pointer_type() == "touch";

    let held = field.clone();
    hear(
        "pointerdown",
        Box::new(move |e| {
            if !finger(&e) {
                // A mouse or a pen: the field has the keys as ever.
                FINGERS.with_borrow_mut(|f| f.quiet = false);
                return;
            }
            let (x, y) = (e.client_x() as f64, e.client_y() as f64);
            let open = page().and_then(|p| p.unit()).is_some_and(|u| u.is_open());
            let has = held.has_focus() && keyboard_up();
            FINGERS.with_borrow_mut(|f| {
                f.last = now();
                f.down.retain(|d| *d != e.pointer_id());
                f.down.push(e.pointer_id());
                if f.down.len() == 1 {
                    f.quiet = !has;
                    f.tap = Some(Tap {
                        id: e.pointer_id(),
                        x,
                        y,
                        moved: false,
                        open,
                    });
                } else {
                    f.tap = None;
                }
            });
        }),
    );
    hear(
        "pointermove",
        Box::new(move |e| {
            if !finger(&e) {
                return;
            }
            let (x, y) = (e.client_x() as f64, e.client_y() as f64);
            FINGERS.with_borrow_mut(|f| {
                f.last = now();
                if let Some(t) = f.tap.as_mut()
                    && t.id == e.pointer_id()
                    && (x - t.x).hypot(y - t.y) > SLOP
                {
                    t.moved = true;
                }
            });
        }),
    );
    for name in ["pointerup", "pointercancel"] {
        hear(
            name,
            Box::new(move |e| {
                if !finger(&e) {
                    return;
                }
                FINGERS.with_borrow_mut(|f| {
                    f.last = now();
                    f.down.retain(|d| *d != e.pointer_id());
                    if e.type_() == "pointercancel" {
                        f.tap = None;
                    }
                });
            }),
        );
    }
    // The finger is up: a tap on the document takes the keys, here and not
    // in `pointerup`, which Safari does not count as the hand's own.
    let field = field.clone();
    let up = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
        let tap = FINGERS.with_borrow_mut(|f| {
            f.last = now();
            f.tap.take().filter(|_| f.quiet)
        });
        if let Some(tap) = tap
            && !tap.moved
            && on_document(tap.y, tap.open)
        {
            FINGERS.with_borrow_mut(|f| f.quiet = false);
            // A field that has the focus already, with no keyboard up, was
            // given it by the page and not by a hand (Safari gives it to a
            // field whose selection is set): taking it again asks for
            // nothing, so it is let go of first.
            if field.has_focus() {
                field.blur();
            }
            field.focus();
            engage(true);
        }
    });
    let _ = window.add_event_listener_with_callback_and_bool(
        "touchend",
        up.as_ref().unchecked_ref(),
        true,
    );
    up.forget();
}
