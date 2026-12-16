//! A browser tab: the app in a page (`apps/flower-web`), with what a
//! browser has in a desktop's place.
//!
//! - **One document.** A tab is one window, so a document opened or made
//!   takes the place of the one shown ([`show`]), asked first if that would
//!   lose changes. Nothing closes, and nothing quits.
//! - [`document`]: `Document`, which the page keeps in the browser's
//!   `localStorage` as it changes, so a reload loses nothing; Save writes it
//!   to a file through the browser's save picker, where it has one, and
//!   downloads it where it does not.
//! - **The keyboard and the clipboard** ([`field`]): winit's canvas hears no
//!   input method and lets no `paste` through, so a text field of the
//!   page's own holds the focus at the caret and hears both. The app's
//!   chords are the Mac's here (`commands::CMD`), whatever keyboard the
//!   browser runs on: [`app_mods`] and [`editor_mods`] turn another
//!   keyboard's into them, and back.
//! - **Pictures** ([`pictures`]): fetched by the page, there being no disk
//!   to read them from.
//! - **Faces**: a browser shows Blitz no system font, so the page brings its
//!   own, and the editor, Blitz and SVG text are all given the same files
//!   ([`start_in_page`]).
//! - [`print`]: a PDF, downloaded.
//! - The settings, in `localStorage` ([`defaults`]). No spelling checker
//!   and no dictionary: the desktop's answers ([`spelling`], [`lookup`]).

pub mod document;
#[cfg(feature = "dom")]
mod events;
mod field;
#[path = "../desktop/lookup.rs"]
pub mod lookup;
mod pictures;
pub mod print;
#[path = "../desktop/spelling.rs"]
pub mod spelling;
mod touch;
#[cfg(feature = "dom")]
pub mod window;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
#[cfg(not(feature = "dom"))]
use std::sync::Arc;
use std::sync::OnceLock;

#[cfg(not(feature = "dom"))]
use blitz_shell::BlitzShellProxy;
use dioxus::html::{Code, Modifiers};
#[cfg(not(feature = "dom"))]
use dioxus_native::FontContext;
use dioxus_native::winit::window::{WindowAttributes, WindowId};
use flower_doc::Format;
use flower_doc_editor::{Faces, InputArea, Picture, Type};
use flower_pages::fonts::{Served, Shelf};
#[cfg(not(feature = "dom"))]
use parley::fontique::{Collection, CollectionOptions, GenericFamily, SourceCache};
use unit::{Answer, Dialog};

use crate::app::{self, AppEvent};
use crate::page::Page;

use field::Field;
use pictures::Pictures;

/// One document's handle, as the shared code holds it.
pub type DocumentRef = Rc<document::Document>;

/// The faces the page brings, as it fetched them: kept for the page's
/// lifetime, which is what lets every [`Faces`] made of them share the
/// bytes.
static FILES: OnceLock<Vec<&'static [u8]>> = OnceLock::new();
/// The body's face and code's, by family: the first and the last of the
/// files the page fetches (`apps/flower-web/index.html`).
const BODY: &str = "Libertinus Serif";
const MONO: &str = "DejaVu Sans Mono";

thread_local! {
    /// The Settings panel, while it is up: its window, and what was added
    /// to the page for it.
    static PANEL: RefCell<Option<(WindowId, Vec<web_sys::Element>)>> = const { RefCell::new(None) };
    /// The page's text field, once the app has started.
    static FIELD: RefCell<Option<Rc<Field>>> = const { RefCell::new(None) };
    static PICTURES: Rc<Pictures> = Rc::default();
    /// The document a first visit opens on, and Open Sample Document shows.
    static SAMPLE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Start the app in the page: `fonts` the faces the page fetched, by their
/// files' names, the body's first; `shelf` every font Typst sets in, its
/// files in `at`; and `sample` the document a first visit opens on.
pub fn start_in_page(fonts: Vec<(String, Vec<u8>)>, shelf: Shelf, at: String, sample: String) {
    console_error_panic_hook::set_once();
    // The page's faces are Typst's too, so it has no need to fetch them.
    let files: Vec<&'static [u8]> = fonts
        .into_iter()
        .map(|(name, f)| {
            let f: &'static [u8] = Vec::leak(f);
            shelf.give(&name, f);
            f
        })
        .collect();
    #[cfg(not(feature = "dom"))]
    blitz_dom::add_svg_fonts(files.iter().map(|f| f.to_vec()));
    let _ = FILES.set(files);
    SAMPLE.set(sample);
    // twig-export's own templates, set in the tab: there is no folder to
    // install another in, and no other process to set one in.
    let _ = flower_pages::set_up(flower_pages::Setup {
        served: Some(Served { shelf, at }),
        ..Default::default()
    });
    app::run();
}

/// The page's faces, as the editor measures with them.
fn faces() -> Faces {
    FILES.get().into_iter().flatten().copied().collect()
}

/// The display choices' type, in the page's faces: a face a browser cannot
/// show Blitz is no choice here. Libertinus has no ⌘, ⌥ or ⇧, which the key
/// chords in a document spell; DejaVu has them all.
pub fn typed(ty: &mut Type) {
    ty.body = format!("\"{BODY}\", \"{MONO}\", serif");
    ty.mono = format!("\"{MONO}\", monospace");
    ty.faces = faces();
}

/// Blitz's font collection: the page's faces and nothing else, with every
/// generic family the stylesheets name — the chrome is `system-ui`, a
/// fallback is `serif` or `monospace` — answered by one of them.
#[cfg(not(feature = "dom"))]
pub fn font_context() -> FontContext {
    let mut cx = FontContext {
        source_cache: SourceCache::new_shared(),
        collection: Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        }),
    };
    for blob in faces().blobs() {
        cx.collection.register_fonts(blob.clone(), None);
    }
    let family = |cx: &mut FontContext, name| cx.collection.family_by_name(name).map(|f| f.id());
    let body = family(&mut cx, BODY);
    let mono = family(&mut cx, MONO);
    // The other face after each, for what it lacks: Libertinus has no ▾,
    // which the toolbar's menus are marked with, and DejaVu has.
    for (generic, faces) in [
        (GenericFamily::Serif, [body, mono]),
        (GenericFamily::SansSerif, [body, mono]),
        (GenericFamily::SystemUi, [body, mono]),
        (GenericFamily::UiSerif, [body, mono]),
        (GenericFamily::UiSansSerif, [body, mono]),
        (GenericFamily::Monospace, [mono, body]),
        (GenericFamily::UiMonospace, [mono, body]),
    ] {
        cx.collection
            .set_generic_families(generic, faces.into_iter().flatten());
    }
    cx
}

/// A window's network provider: the browser's own fetch, through blitz-net.
#[cfg(not(feature = "dom"))]
pub fn net(proxy: &BlitzShellProxy) -> Arc<dyn blitz_traits::net::NetProvider> {
    blitz_net::Provider::shared(Some(Arc::new(proxy.clone()) as _))
}

/// Whether typing would go nowhere for now, and the caret is hidden: under
/// a finger, until a tap on the document has raised the keyboard.
pub fn idle() -> bool {
    touch::idle()
}

/// How much of the page's foot an on-screen keyboard covers, in CSS pixels.
pub fn covered() -> f64 {
    touch::covered()
}

/// Run `f` on the handler's next turn.
pub fn later(f: impl FnOnce() + 'static) {
    app::on_turn(f);
}

/// The event loop's own settings: winit's defaults.
#[cfg(not(feature = "dom"))]
pub fn event_loop(_builder: &mut dioxus_native::winit::event_loop::EventLoopBuilder) {}

/// A document window's attributes: the tab's.
pub fn document_window(attributes: WindowAttributes) -> WindowAttributes {
    attributes
}

/// A window's attributes, any window's: a canvas winit adds to the page,
/// shown at once, and sized by the page's stylesheet — a size given here
/// would be written on the canvas over it.
#[cfg(not(feature = "dom"))]
pub fn identified(mut attributes: WindowAttributes) -> WindowAttributes {
    use dioxus_native::winit::platform::web::WindowAttributesWeb;
    attributes.surface_size = None;
    attributes.min_surface_size = None;
    attributes.visible = true;
    attributes.with_platform_attributes(Box::new(WindowAttributesWeb::default().with_append(true)))
}

/// How far a document's page runs up behind a title bar: a tab has none.
pub const TITLE_BAR: f64 = 0.0;

/// The page in the window that last had focus.
pub fn main_page() -> Option<WindowId> {
    app::last_focused()
        .filter(|id| app::is_open(*id))
        .or_else(|| {
            app::pages()
                .into_iter()
                .find(|p| !p.is_settings())
                .map(|p| p.window.id())
        })
}

/// Before the loop runs: nothing to set up.
pub fn start() {}

/// The loop is running: the page's text field, and the document the page
/// kept from the last visit — or, on a first one, or with `?demo` in the
/// address, the sample.
pub fn launched() {
    let field = Field::new();
    field.listen();
    #[cfg(feature = "dom")]
    events::listen();
    FIELD.set(Some(field));
    PICTURES.with(|p| {
        p.on_arrival(|| {
            for page in app::pages() {
                app::post(AppEvent::Refresh(page.window.id()));
            }
        })
    });
    let demo = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .is_some_and(|s| s.trim_start_matches('?').split('&').any(|p| p == "demo"));
    let kept = (!demo).then(document::Document::kept).flatten();
    show(kept.unwrap_or_else(|| document::Document::untitled(Format::Markdown, true)));
}

/// Show `document` in the tab, in place of what it shows.
pub fn show(document: DocumentRef) {
    for page in app::pages() {
        if !page.is_settings() {
            app::post(AppEvent::Close(page.window.id()));
        }
    }
    app::post(AppEvent::Show(document));
}

/// `then`, once the document shown may go: at once if it has nothing
/// unsaved, and otherwise if the reader says to discard what is.
fn leaving(then: impl FnOnce() + 'static) {
    let page = main_page().and_then(app::page);
    let Some(page) = page.filter(|p| p.dirty().unwrap_or(false)) else {
        return then();
    };
    let (Some(unit), Some(document)) = (page.unit(), page.document()) else {
        return then();
    };
    let dialog = Dialog::new(format!("Discard changes to “{}”?", document.title()))
        .message("They have not been saved to a file. To keep them, cancel and save first.")
        .buttons("Discard Changes", "Cancel")
        .destructive();
    let mut then = Some(then);
    page.in_scope(|| {
        unit.open_dialog(dialog, move |answer| {
            if let (Answer::Ok(_), Some(then)) = (answer, then.take()) {
                app::on_turn(then);
            }
        })
    });
}

/// File ▸ Open…: the browser's file picker, then the file chosen, in the
/// place of the document shown.
pub fn open_panel() {
    leaving(document::pick);
}

/// A file dropped on the page, or chosen: opened in the place of the
/// document shown, if it is one Flower opens.
pub fn open_file(file: web_sys::File) {
    leaving(move || document::open(file, None));
}

/// Whether `name` is a file Flower opens: a document or a data file.
pub fn opens(name: &str) -> bool {
    document::kind_of(name).is_some()
}

/// Insert ▸ Image…: the browser's file chooser for one picture, kept in
/// the page's memory under its name; `then` the name, as the document will
/// link to it. `folder` is a desktop's.
pub fn pick_picture(page: &Page, _folder: Option<PathBuf>, then: fn(&Page, PathBuf)) {
    let id = page.window.id();
    let accept: Vec<String> = crate::insert::PICTURES
        .iter()
        .map(|e| format!(".{e}"))
        .collect();
    document::choose(&accept.join(","), move |file| {
        wasm_bindgen_futures::spawn_local(async move {
            let Some(bytes) = document::bytes_of(&file).await else {
                return;
            };
            let name = keep_picture(&file.name(), bytes);
            app::on_turn(move || {
                if let Some(page) = app::page(id) {
                    then(&page, PathBuf::from(name));
                }
            });
        });
    });
}

/// Keep a picture's bytes in the page's memory; the name the document
/// links to it by.
pub fn keep_picture(name: &str, bytes: Vec<u8>) -> String {
    PICTURES.with(|p| p.keep(name, bytes))
}

/// The picture a document's link names, once the page has loaded it.
pub fn picture(dest: &str) -> Option<Picture> {
    PICTURES.with(|p| p.get(dest))
}

/// Where the caret is, and the text around it: the page's field goes there.
pub fn input_area(area: &InputArea) {
    FIELD.with_borrow(|f| {
        if let Some(f) = f {
            f.place(area);
        }
    });
}

/// File ▸ New: an untitled document of `format`, in the place of the one
/// shown.
pub fn new_document(format: Format) {
    leaving(move || show(document::Document::untitled(format, false)));
}

/// Help ▸ Open Sample Document.
pub fn open_sample() {
    leaving(|| show(document::Document::untitled(Format::Markdown, true)));
}

/// File ▸ Quit: a tab is closed by its browser.
pub fn quit() {}

/// A tab stays when its document goes: another takes its place.
pub const QUITS_WITH_LAST_WINDOW: bool = false;

/// The keys of the commands a menu bar would answer, and the editor does
/// not: whether `code` with `mods` was one, done.
pub fn shortcut(page: &Page, code: &Code, mods: Modifiers) -> bool {
    let Some(c) = crate::menus::file()
        .into_iter()
        .chain(crate::menus::keyed())
        .filter_map(|n| match n {
            crate::menus::Node::Item(_, c) => Some(c),
            _ => None,
        })
        .find(|c| c.shortcut() == Some((*code, mods)))
    else {
        return false;
    };
    app::post(AppEvent::Command(page.window.id(), c));
    true
}

/// Where the sample's pictures are: beside the page.
pub fn resources() -> PathBuf {
    PathBuf::new()
}

/// The sample document's text, which the page brought.
pub fn sample() -> String {
    SAMPLE.with_borrow(String::clone)
}

/// A web address, in a new tab. Anything else names a file beside the
/// document, and a document in a tab has none.
pub fn open_url(what: &str) {
    let web = ["https:", "http:", "mailto:"]
        .iter()
        .any(|scheme| what.starts_with(scheme));
    if let (true, Some(window)) = (web, web_sys::window()) {
        let _ = window.open_with_url_and_target(what, "_blank");
    }
}

/// The emoji and symbols picker: the system's own shortcut opens it.
pub fn character_palette() {}

/// The menus have new items: none to rebuild, since the app's menus are
/// drawn from `menus.rs` each time one opens.
pub fn menus_changed() {}

/// Every font family there is: the page's two.
pub fn font_families() -> Vec<String> {
    vec![BODY.into(), MONO.into()]
}

/// Whether the browser runs on a Mac, an iPhone or an iPad, whose command
/// key is ⌘ — the editor's own rule (flower-doc-editor's `input.rs`).
pub fn mac_keys() -> bool {
    thread_local! {
        static MAC: bool = web_sys::window()
            .and_then(|w| w.navigator().user_agent().ok())
            .is_some_and(|ua| ["Macintosh", "iPhone", "iPad"].iter().any(|p| ua.contains(p)));
    }
    MAC.with(|m| *m)
}

/// A chord as the keyboard has it, as the app reads it: a Mac's as it is.
/// On any other, Ctrl is the command key, which is ⌘ here; and Ctrl+Alt
/// with a digit is the paragraph styles' chord, which is ⌃ here.
pub fn app_mods(code: &Code, mods: Modifiers) -> Modifiers {
    if mac_keys() || !mods.contains(Modifiers::CONTROL) {
        return mods;
    }
    if mods.contains(Modifiers::ALT) && is_digit(code) {
        return mods - Modifiers::ALT;
    }
    (mods - Modifiers::CONTROL) | Modifiers::META
}

/// One of the app's chords as the editor reads it, which reads the
/// keyboard the browser runs on: [`app_mods`], undone.
pub fn editor_mods(mods: Modifiers) -> Modifiers {
    if mac_keys() {
        return mods;
    }
    if mods.contains(Modifiers::CONTROL) {
        return mods | Modifiers::ALT;
    }
    if mods.contains(Modifiers::META) {
        return (mods - Modifiers::META) | Modifiers::CONTROL;
    }
    mods
}

fn is_digit(code: &Code) -> bool {
    format!("{code:?}").starts_with("Digit")
}

/// The app's settings, in the browser's `localStorage`: a key each, under
/// `flower:`.
pub mod defaults {
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    fn name(key: &str) -> String {
        format!("flower:{key}")
    }

    /// The value under `key`, as a string: a Bool reads as "0" or "1".
    pub fn string(key: &str) -> Option<String> {
        storage()?.get_item(&name(key)).ok()?
    }

    pub fn set(key: &str, value: &str) {
        if let Some(s) = storage() {
            let _ = s.set_item(&name(key), value);
        }
    }

    pub fn set_bool(key: &str, value: bool) {
        set(key, if value { "1" } else { "0" });
    }

    pub fn remove(key: &str) {
        if let Some(s) = storage() {
            let _ = s.remove_item(&name(key));
        }
    }
}

/// The clipboard: the page's own, which the field's `copy`, `cut` and
/// `paste` events fill and read, and the system's beside it as text.
pub mod clipboard {
    use flower_doc_editor::Clipboard;

    use super::FIELD;

    pub fn write(text: &str, html: Option<&str>) -> Result<(), String> {
        let in_event = FIELD.with_borrow(|f| {
            let Some(f) = f else { return false };
            *f.board.borrow_mut() = Clipboard {
                text: Some(text.into()),
                html: html.map(Into::into),
            };
            f.in_clipboard_event()
        });
        // The system's too, as text, for a paste outside the page — unless
        // this is the browser's own `copy` or `cut`, which carries both
        // flavours, and which a later write of the text alone would undo.
        // The promise settles later, and a refusal leaves the page's copy.
        if !in_event && let Some(window) = web_sys::window() {
            let _ = window.navigator().clipboard().write_text(text);
        }
        Ok(())
    }

    pub fn read() -> Clipboard {
        FIELD
            .with_borrow(|f| f.as_ref().map(|f| f.board.borrow().clone()))
            .unwrap_or_default()
    }

    /// A tab does not quit.
    pub fn release() {}
}

/// Give the keys to `page`'s canvas: a text field of the page's own is
/// typed in through winit and Blitz, which hear the canvas.
#[cfg(not(feature = "dom"))]
pub fn focus_canvas(page: &Page) {
    use dioxus_native::winit::platform::web::WindowExtWeb;
    if let Some(canvas) = page.window.canvas() {
        let _ = canvas.focus();
    }
}

/// Give the keys back to the page's field, which a document is typed in
/// through.
pub fn focus_field() {
    FIELD.with_borrow(|f| {
        if let Some(f) = f {
            f.focus();
        }
    });
}

/// Dress `window` as a panel over the page, `size` CSS pixels: the Settings
/// window, in a tab, which has the one window. A press beside it closes it.
#[cfg(not(feature = "dom"))]
pub fn panel(window: &dyn dioxus_native::winit::window::Window, size: (f64, f64)) {
    use dioxus_native::winit::platform::web::WindowExtWeb;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    let id = window.id();
    let Some(canvas) = window.canvas().map(|c| c.clone()) else {
        return;
    };
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let (w, h) = size;
    let _ = canvas.set_attribute(
        "style",
        &format!(
            "position: fixed; left: 50%; top: 50%; width: {w}px; height: {h}px; \
             max-width: 100vw; max-height: 100vh; transform: translate(-50%, -50%); \
             z-index: 11; border-radius: 10px; box-shadow: 0 12px 48px rgba(0, 0, 0, 0.35);"
        ),
    );
    let mut added: Vec<web_sys::Element> = vec![canvas.into()];
    if let Ok(veil) = doc.create_element("div") {
        let _ = veil.set_attribute(
            "style",
            "position: fixed; inset: 0; z-index: 10; background: rgba(0, 0, 0, 0.25);",
        );
        // The press's own default would take the focus to the page's body,
        // after the panel has gone and the field has it back.
        let close = Closure::<dyn Fn(web_sys::Event)>::new(move |e: web_sys::Event| {
            e.prevent_default();
            app::post(AppEvent::Close(id));
        });
        let _ = veil.add_event_listener_with_callback("mousedown", close.as_ref().unchecked_ref());
        close.forget();
        if let Some(body) = doc.body() {
            let _ = body.append_child(&veil);
        }
        added.push(veil);
    }
    PANEL.set(Some((id, added)));
}

/// Window `id` has gone: what the page had for it goes too.
pub fn closed(id: WindowId) {
    let gone = PANEL.with_borrow_mut(|p| {
        if p.as_ref().is_some_and(|(panel, _)| *panel == id) {
            p.take()
        } else {
            None
        }
    });
    let was_panel = gone.is_some();
    for element in gone.into_iter().flat_map(|(_, added)| added) {
        element.remove();
    }
    // The keys were the panel's canvas's, which is gone.
    if was_panel {
        focus_field();
    }
}

/// A text field of the page's own is the browser's, and has the keys
/// already: the press that focused it gave it them.
#[cfg(feature = "dom")]
pub fn focus_canvas(_page: &Page) {}

/// Dress `window` as a panel over the page: the Settings window, in a tab,
/// which has the one window. Its element is the whole page's size, so that
/// the menus it opens are placed by the same measure as any; what is in it
/// is in the middle (`prefs.rs`), and a press beside that closes it.
#[cfg(feature = "dom")]
pub fn panel(window: &dyn dioxus_native::winit::window::Window, _size: (f64, f64)) {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    let id = window.id();
    let Some(root) = app::root(id) else { return };
    let _ = root.set_attribute("data-panel", "");
    let close = Closure::<dyn Fn(web_sys::Event)>::new(move |e: web_sys::Event| {
        let beside = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|t| {
                t.closest(".prefs, [class*=\"unit-menu\"]")
                    .ok()
                    .flatten()
                    .is_none()
            });
        let open = app::page(id)
            .and_then(|p| p.unit())
            .is_some_and(|u| u.is_open());
        if beside && !open {
            app::post(AppEvent::Close(id));
        }
    });
    let _ = root.add_event_listener_with_callback("mousedown", close.as_ref().unchecked_ref());
    close.forget();
    PANEL.set(Some((id, Vec::new())));
}

/// An element for a window's page, over whatever the tab shows.
#[cfg(feature = "dom")]
pub fn add_root() -> web_sys::Element {
    let doc = web_sys::window()
        .and_then(|w| w.document())
        .expect("a document");
    let root = doc.create_element("div").expect("an element");
    root.set_class_name("flower-window");
    if let Some(body) = doc.body() {
        let _ = body.append_child(&root);
    }
    root
}

/// The browser window's size, in CSS pixels.
#[cfg(feature = "dom")]
pub fn inner_size() -> (u32, u32) {
    let Some(w) = web_sys::window() else {
        return (800, 600);
    };
    let px = |v: Result<wasm_bindgen::JsValue, _>| {
        v.ok().and_then(|v| v.as_f64()).unwrap_or(800.0) as u32
    };
    (px(w.inner_width()), px(w.inner_height()))
}

/// Whether the system is dark.
#[cfg(feature = "dom")]
pub fn system_dark() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten())
        .is_some_and(|m| m.matches())
}

/// After a turn. What had the keys may have left the page with them, a
/// dialog's field or the Settings panel: they are the page's field's again,
/// unless a finger has not asked for a keyboard.
#[cfg(feature = "dom")]
pub fn settled() {
    let nowhere = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.active_element())
        .is_none_or(|e| e.tag_name() == "BODY");
    if nowhere && !field::typing() && !touch::idle() {
        focus_field();
    }
}
