//! The hidden text field the keys, the input method and the clipboard come
//! through: the app's `platform/web/field.rs`, cut to what the spike tries.
//! What is gone is the canvas's: taking the focus back from it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::str::FromStr;

use dioxus::html::{Code, Key, Modifiers, NamedKey};
use dioxus_native::winit::event::{Ime, WindowEvent};
use flower_doc_editor::{Clipboard, InputArea};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{ClipboardEvent, CompositionEvent, HtmlTextAreaElement, InputEvent, KeyboardEvent};

use crate::app::app;

pub struct Field {
    area: HtmlTextAreaElement,
    pub board: RefCell<Clipboard>,
    plain: Cell<bool>,
    listening: Cell<bool>,
    /// Under the pointer, for the browser's menu ([`Field::under`]).
    menu: Cell<bool>,
}

impl Field {
    pub fn new() -> Rc<Self> {
        let doc = web_sys::window()
            .and_then(|w| w.document())
            .expect("a document");
        let area: HtmlTextAreaElement = doc
            .create_element("textarea")
            .expect("a textarea")
            .unchecked_into();
        for (name, value) in [
            ("aria-label", "Document"),
            ("autocomplete", "off"),
            ("wrap", "off"),
            (
                "style",
                "position: fixed; left: 0; top: 0; width: 1px; height: 1em; margin: 0; \
                 padding: 0; border: 0; outline: none; resize: none; overflow: hidden; \
                 white-space: pre; font-size: 16px; opacity: 0; pointer-events: none; z-index: 1;",
            ),
        ] {
            let _ = area.set_attribute(name, value);
        }
        if let Some(body) = doc.body() {
            let _ = body.append_child(&area);
        }
        Rc::new(Self {
            area,
            board: RefCell::default(),
            plain: Cell::new(false),
            listening: Cell::new(false),
            menu: Cell::new(false),
        })
    }

    /// Put the field at the caret, where the browser opens an input
    /// method's candidates.
    pub fn place(&self, at: &InputArea) {
        if self.menu.get() {
            return;
        }
        let style = self.area.style();
        let _ = style.set_property("left", &format!("{}px", at.x));
        let _ = style.set_property("top", &format!("{}px", at.y));
        let _ = style.set_property("height", &format!("{}px", at.height.max(1.0)));
    }

    fn focus(&self) {
        let opts = web_sys::FocusOptions::new();
        opts.set_prevent_scroll(true);
        let _ = self.area.focus_with_options(&opts);
    }

    /// A right press on the pages: the field goes under the pointer, so the
    /// browser's menu is a text field's (Cut, Copy, Paste) and not a
    /// picture's, and its choices arrive as the field's own events. Paste
    /// from it asks for no permission, as a menu drawn by the page would.
    fn under(&self, e: &web_sys::MouseEvent) {
        let on_pages = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|t| t.closest(".pages").ok().flatten().is_some());
        if !on_pages || !(e.button() == 2 || (e.button() == 0 && e.ctrl_key() && mac())) {
            return;
        }
        self.menu.set(true);
        let style = self.area.style();
        for (name, value) in [
            ("left", format!("{}px", e.client_x() - 8)),
            ("top", format!("{}px", e.client_y() - 8)),
            ("width", "16px".into()),
            ("height", "16px".into()),
            ("z-index", "10".into()),
            ("pointer-events", "auto".into()),
        ] {
            let _ = style.set_property(name, &value);
        }
    }

    /// The menu is about to open, the press handled: hold what is selected,
    /// which is what makes Cut and Copy choices.
    fn hold_selection(&self) {
        let Some(app) = self.menu.get().then(app).flatten() else {
            return;
        };
        let text = app
            .ed
            .doc()
            .selected_text()
            .map(str::to_owned)
            .unwrap_or_default();
        self.area.set_value(&text);
        self.focus();
        self.area.select();
    }

    /// The pointer moved again, the menu gone: back to the caret.
    fn back(&self) {
        if !self.menu.replace(false) {
            return;
        }
        self.area.set_value("");
        let style = self.area.style();
        for (name, value) in [
            ("width", "1px"),
            ("z-index", "1"),
            ("pointer-events", "none"),
        ] {
            let _ = style.set_property(name, value);
        }
        if let Some(app) = app() {
            app.run(|| app.ed.ime_area());
        }
    }

    pub fn listen(self: &Rc<Self>) {
        if self.listening.replace(true) {
            return;
        }
        let on = |name: &str, f: fn(&Field, &web_sys::Event)| {
            let field = self.clone();
            let f =
                Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| f(&field, &e));
            let _ = self
                .area
                .add_event_listener_with_callback(name, f.as_ref().unchecked_ref());
            f.forget();
        };
        on("keydown", |f, e| f.keydown(e.unchecked_ref()));
        on("beforeinput", |f, e| f.beforeinput(e.unchecked_ref()));
        on("compositionupdate", |f, e| {
            f.composition(e.unchecked_ref(), false)
        });
        on("compositionend", |f, e| {
            f.composition(e.unchecked_ref(), true)
        });
        on("copy", |f, e| f.copy(e.unchecked_ref(), false));
        on("cut", |f, e| f.copy(e.unchecked_ref(), true));
        on("paste", |f, e| f.paste(e.unchecked_ref()));
        // Heard on the way down, before the pages': the menu's target is
        // what is under the pointer once the press has been handled.
        let window = web_sys::window().expect("a window");
        let hear = |name: &str, f: fn(&Field, &web_sys::MouseEvent)| {
            let field = self.clone();
            let f = Closure::<dyn FnMut(web_sys::MouseEvent)>::new(move |e| f(&field, &e));
            let _ = window.add_event_listener_with_callback_and_bool(
                name,
                f.as_ref().unchecked_ref(),
                true,
            );
            f.forget();
        };
        hear("mousedown", |f, e| {
            f.back();
            f.under(e);
        });
        hear("contextmenu", |f, _| f.hold_selection());
        hear("mousemove", |f, e| {
            if e.buttons() == 0 {
                f.back();
            }
        });
        // A press on the pages keeps the focus where it is (they prevent its
        // default); after one anywhere else, the field has it again.
        let field = self.clone();
        let up = Closure::<dyn FnMut()>::new(move || field.focus());
        let _ = web_sys::window()
            .expect("a window")
            .add_event_listener_with_callback("pointerup", up.as_ref().unchecked_ref());
        up.forget();
        self.focus();
    }

    fn chord(&self, key: Key, code: Code, mods: Modifiers) -> bool {
        app().is_some_and(|a| a.key(key, code, mods))
    }

    fn named(&self, key: NamedKey, code: Code, mods: Modifiers) {
        self.chord(Key::Named(key), code, mods);
    }

    fn keydown(&self, e: &KeyboardEvent) {
        if e.is_composing() || e.key_code() == 229 {
            return;
        }
        let name = e.key();
        if matches!(name.as_str(), "Dead" | "Process" | "Unidentified") {
            return;
        }
        let key = Key::from_str(&name).unwrap_or(Key::Named(NamedKey::Unidentified));
        let code = Code::from_str(&e.code()).unwrap_or(Code::Unidentified);
        let mut mods = Modifiers::empty();
        mods.set(Modifiers::SHIFT, e.shift_key());
        mods.set(Modifiers::CONTROL, e.ctrl_key());
        mods.set(Modifiers::ALT, e.alt_key());
        mods.set(Modifiers::META, e.meta_key());
        let command = mods.contains(command_key());
        // Typed: `beforeinput` says what.
        if matches!(key, Key::Character(_)) && !command {
            return;
        }
        // The clipboard's chords are the browser's own events.
        if command && !e.alt_key() && matches!(code, Code::KeyC | Code::KeyX | Code::KeyV) {
            self.plain.set(e.shift_key());
            return;
        }
        if self.chord(key, code, mods) {
            e.prevent_default();
        }
    }

    fn beforeinput(&self, e: &InputEvent) {
        let kind = e.input_type();
        if e.is_composing()
            || matches!(
                kind.as_str(),
                "insertCompositionText" | "deleteCompositionText" | "insertFromComposition"
            )
        {
            return;
        }
        e.prevent_default();
        let none = Modifiers::empty();
        match kind.as_str() {
            "insertText" | "insertReplacementText" => {
                let text = e.data().unwrap_or_default();
                match text.as_str() {
                    "" => {}
                    "\n" => self.named(NamedKey::Enter, Code::Enter, none),
                    _ => {
                        self.chord(Key::Character(text), Code::Unidentified, none);
                    }
                }
            }
            "insertParagraph" => self.named(NamedKey::Enter, Code::Enter, none),
            "insertLineBreak" => self.named(NamedKey::Enter, Code::Enter, Modifiers::SHIFT),
            "deleteContentBackward" => self.named(NamedKey::Backspace, Code::Backspace, none),
            "deleteContentForward" => self.named(NamedKey::Delete, Code::Delete, none),
            _ => {}
        }
    }

    fn composition(&self, e: &CompositionEvent, end: bool) {
        let Some(app) = app() else { return };
        let text = e.data().unwrap_or_default();
        let len = text.len();
        app.event(&WindowEvent::Ime(Ime::Preedit(
            if end { String::new() } else { text.clone() },
            (!end).then_some((len, len)),
        )));
        if end {
            if !text.is_empty() {
                app.event(&WindowEvent::Ime(Ime::Commit(text)));
            }
            // The field held what was composed; the document has it now.
            self.area.set_value("");
        }
    }

    fn copy(&self, e: &ClipboardEvent, cut: bool) {
        let (Some(data), Some(app)) = (e.clipboard_data(), app()) else {
            return;
        };
        let (key, code) = if cut {
            ("x", Code::KeyX)
        } else {
            ("c", Code::KeyC)
        };
        if app.ed.doc().selection().is_none() {
            return;
        }
        e.prevent_default();
        self.chord(Key::Character(key.into()), code, command_key());
        let board = self.board.borrow();
        let _ = data.set_data("text/plain", board.text.as_deref().unwrap_or_default());
        if let Some(html) = &board.html {
            let _ = data.set_data("text/html", html);
        }
    }

    fn paste(&self, e: &ClipboardEvent) {
        let Some(data) = e.clipboard_data() else {
            return;
        };
        e.prevent_default();
        let get = |kind: &str| data.get_data(kind).ok().filter(|s| !s.is_empty());
        *self.board.borrow_mut() = Clipboard {
            text: get("text/plain"),
            html: get("text/html"),
        };
        let mut mods = command_key();
        mods.set(Modifiers::SHIFT, self.plain.replace(false));
        self.chord(Key::Character("v".into()), Code::KeyV, mods);
    }
}

/// Whether the browser is on a Mac, an iPhone or an iPad.
fn mac() -> bool {
    web_sys::window()
        .and_then(|w| w.navigator().user_agent().ok())
        .is_some_and(|ua| {
            ["Macintosh", "iPhone", "iPad"]
                .iter()
                .any(|p| ua.contains(p))
        })
}

/// ⌘ there, Ctrl elsewhere: the editor's own rule.
fn command_key() -> Modifiers {
    if mac() {
        Modifiers::META
    } else {
        Modifiers::CONTROL
    }
}
