//! What the app's windows have in common, whatever draws them: the events
//! the platform posts, the pages open, the display choices, and how a
//! document's window, a data file's and Settings are opened and closed.
//!
//! Two loops run them, each a [`Windows`]. In an app, and in a browser's
//! canvas, it is `blitz`: blitz-shell's, on winit's event loop. In a
//! browser's page, with the `dom` feature, it is `dom`: each window a tree
//! dioxus-web keeps in the page, on the browser's own loop.
//!
//! Everything the platform tells the app — a document wanting its window,
//! a menu item chosen, a revert, the spelling checker's answer — arrives
//! outside the loop's turn. It is [`post`]ed as an [`AppEvent`], or queued
//! with [`on_turn`], and the loop takes it on its next turn ([`drain`]). So
//! the editor is only ever touched from a turn, never while what draws it
//! holds its document borrowed.

use std::any::Any;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;

use dioxus::prelude::*;
use dioxus_native::LogicalSize;
use dioxus_native::winit::window::{Window, WindowAttributes, WindowId};
use flower_doc_editor::Context;

use crate::commands::{AppState, Command};
use crate::data::DataInit;
use crate::guard::guard;
use crate::page::{DocInit, Page, PageKind};
use crate::platform::{self, DocumentRef};
use crate::settings::Settings;
use crate::shell::Shell;

#[cfg(not(all(target_arch = "wasm32", feature = "dom")))]
mod blitz;
#[cfg(not(all(target_arch = "wasm32", feature = "dom")))]
use blitz as imp;
#[cfg(all(target_arch = "wasm32", feature = "dom"))]
mod dom;
#[cfg(all(target_arch = "wasm32", feature = "dom"))]
use dom as imp;

#[cfg(all(test, not(target_arch = "wasm32")))]
pub use imp::{net, proxy};
pub use imp::{poll, run};
#[cfg(all(target_arch = "wasm32", feature = "dom"))]
pub use imp::{recoloured, resized, wake};

/// What a window is made of, by the loop that draws it.
pub trait Windows {
    /// Make a window: a `VirtualDom` on `root` with `contexts`, built, in a
    /// window dressed as `attributes` say.
    fn make(
        &mut self,
        root: fn() -> Element,
        contexts: Vec<Box<dyn Any>>,
        attributes: WindowAttributes,
    ) -> (Arc<dyn Window>, Rc<dioxus_vdom::Runtime>);
    /// The window goes, with all it holds.
    fn remove(&mut self, id: WindowId);
    /// Put an element in a window's `<head>`.
    fn head(
        &mut self,
        id: WindowId,
        name: &str,
        attributes: &[(String, String)],
        contents: Option<String>,
    );
    /// The app is over.
    fn quit(&mut self);
}

/// What the platform asked for, outside the handler's turn.
pub enum AppEvent {
    /// A document was opened or made and wants its window.
    Show(DocumentRef),
    /// A document read its file again — Revert, or a change made outside
    /// the app — and its window shows the new source.
    Reload(WindowId, String),
    /// A document's file moved or was named: its pictures' paths follow.
    Moved(WindowId),
    /// Redraw a window: something outside its editor changed what it shows.
    Refresh(WindowId),
    /// A command, for the window it acts on.
    Command(WindowId, Command),
    /// The editor asked for its context menu.
    ContextMenu(WindowId, Context),
    /// Settings, made or brought forward.
    ShowSettings,
    /// A display choice changed: every window draws with it.
    SettingsChanged,
    /// A document may close, and its window goes.
    Close(WindowId),
    /// Put an element in a window's `<head>` (`head.rs`).
    Head(WindowId, String, Vec<(String, String)>, Option<String>),
    /// Run this on the handler's turn.
    Run(Box<dyn FnOnce()>),
}

thread_local! {
    static QUEUE: RefCell<VecDeque<AppEvent>> = RefCell::default();
    static PAGES: RefCell<HashMap<WindowId, Rc<Page>>> = RefCell::default();
    /// The window that last had focus.
    static FOCUSED: std::cell::Cell<Option<WindowId>> = const { std::cell::Cell::new(None) };
    /// The display choices every window shares.
    static SETTINGS: RefCell<Settings> = RefCell::new(Settings::load());
}

/// Ask the loop for `event` on its next turn.
pub fn post(event: AppEvent) {
    QUEUE.with_borrow_mut(|q| q.push_back(event));
    imp::wake();
}

/// Run `f` on the handler's next turn.
pub fn on_turn(f: impl FnOnce() + 'static) {
    post(AppEvent::Run(Box::new(f)));
}

/// A closure parked on the handler's thread until another thread answers
/// it ([`park`], [`unpark`]): a system dialog, run off the handler so the
/// windows keep drawing while it is up.
type Parked = Box<dyn FnOnce(Box<dyn Any + Send>)>;

thread_local! {
    static PARKED: RefCell<HashMap<u64, Parked>> = RefCell::default();
    static NEXT_PARKED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Where another thread sends a parked closure its answer.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub struct Token {
    id: u64,
    waker: imp::Waker,
}

/// An answer for a parked closure, as it crosses to the loop's thread.
pub struct Answer {
    id: u64,
    value: std::sync::Mutex<Option<Box<dyn Any + Send>>>,
}

/// Park `then` until another thread [`unpark`]s the token with its answer;
/// it runs on the handler's turn.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn park<T: Send + 'static>(then: impl FnOnce(T) + 'static) -> Token {
    let id = NEXT_PARKED.replace(NEXT_PARKED.get() + 1);
    let parked: Parked = Box::new(move |value| {
        if let Ok(value) = value.downcast::<T>() {
            then(*value);
        }
    });
    PARKED.with_borrow_mut(|p| p.insert(id, parked));
    Token {
        id,
        waker: imp::Waker::new(),
    }
}

/// Answer a parked closure, from any thread.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn unpark<T: Send + 'static>(token: Token, answer: T) {
    token.waker.answer(Answer {
        id: token.id,
        value: std::sync::Mutex::new(Some(Box::new(answer))),
    });
}

/// Run the closure an answer is for.
fn answered(answer: &Answer) {
    let value = answer.value.lock().ok().and_then(|mut v| v.take());
    let parked = PARKED.with_borrow_mut(|p| p.remove(&answer.id));
    if let (Some(value), Some(parked)) = (value, parked) {
        parked(value);
    }
}

/// The page in window `id`.
pub fn page(id: WindowId) -> Option<Rc<Page>> {
    PAGES.with_borrow(|p| p.get(&id).cloned())
}

/// Every page open.
pub fn pages() -> Vec<Rc<Page>> {
    PAGES.with_borrow(|p| p.values().cloned().collect())
}

/// Whether the app has a page by this id still: a platform callback's
/// window may have closed since it was queued.
pub fn is_open(id: WindowId) -> bool {
    PAGES.with_borrow(|p| p.contains_key(&id))
}

/// The window that last had focus, if any has.
pub fn last_focused() -> Option<WindowId> {
    FOCUSED.get()
}

/// The display choices.
pub fn settings() -> Settings {
    SETTINGS.with_borrow(Settings::clone)
}

/// Change the display choices, store them, and redraw every window.
pub fn set_settings(s: Settings) {
    if SETTINGS.with_borrow(|now| *now == s) {
        return;
    }
    s.store();
    SETTINGS.with_borrow_mut(|now| *now = s);
    crate::menus::changed();
    post(AppEvent::SettingsChanged);
}

/// What the app holds that menus tick.
pub fn app_state() -> AppState {
    let s = settings();
    AppState {
        switches: platform::spelling::switches(),
        size: s.size,
        template: s.template,
    }
}

/// An app command, done now.
pub fn run_app(c: Command) {
    match c {
        Command::New(format) => platform::new_document(format),
        Command::Open => platform::open_panel(),
        #[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
        Command::OpenRecent(path) => {
            platform::open_file(&path);
        }
        #[cfg(not(any(target_os = "macos", target_arch = "wasm32")))]
        Command::ClearRecents => platform::recents::clear(),
        Command::Quit => platform::quit(),
        Command::OpenSample => platform::open_sample(),
        Command::Settings => post(AppEvent::ShowSettings),
        Command::Size(size) => set_settings(Settings { size, ..settings() }),
        Command::Template(template) => set_settings(Settings {
            template,
            ..settings()
        }),
        Command::Switch(s) => platform::spelling::toggle(s),
        Command::ShowSubstitutions => platform::spelling::show_substitutions(),
        _ => {}
    }
}

/// The loop is running: hear what no window's event tells of (a phone's
/// keyboard, and the system going dark), and open the platform's first
/// document.
fn launched() {
    thread_local! {
        static WATCH: RefCell<Option<unit_native::Watch>> = const { RefCell::new(None) };
    }
    WATCH.set(Some(unit_native::watch(|| {
        on_turn(|| {
            for page in pages() {
                page.tell();
            }
        });
    })));
    platform::launched();
}

/// Take what the platform asked for since the last turn.
fn drain(windows: &mut dyn Windows) {
    while let Some(event) = QUEUE.with_borrow_mut(VecDeque::pop_front) {
        guard(|| handle(windows, event));
    }
}

/// After a turn: every page brings its chrome — the toolbar, the menus'
/// ticks, the document's edited state — up to date with its editor.
fn settle() {
    for p in pages() {
        guard(|| p.sync());
    }
}

fn handle(windows: &mut dyn Windows, event: AppEvent) {
    match event {
        AppEvent::Show(document) => open(windows, document),
        AppEvent::Reload(id, source) => {
            if let Some(p) = page(id) {
                p.reload(source);
            }
        }
        AppEvent::Moved(id) => {
            if let Some(p) = page(id) {
                p.moved();
            }
        }
        AppEvent::Refresh(id) => {
            if let Some(p) = page(id) {
                p.refresh();
            }
        }
        AppEvent::Command(id, c) => {
            if let Some(p) = page(id) {
                p.command(c);
            }
        }
        AppEvent::ContextMenu(id, cx) => {
            if let Some(p) = page(id) {
                crate::context::show(&p, &cx);
            }
        }
        AppEvent::ShowSettings => show_settings(windows),
        AppEvent::SettingsChanged => {
            for p in pages() {
                p.settings_changed();
            }
        }
        AppEvent::Close(id) => {
            close(windows, id);
            if platform::QUITS_WITH_LAST_WINDOW && !pages().iter().any(|p| !p.is_settings()) {
                platform::clipboard::release();
                windows.quit();
            }
        }
        AppEvent::Head(id, name, attributes, contents) => {
            windows.head(id, &name, &attributes, contents);
        }
        AppEvent::Run(f) => f(),
    }
}

/// A new document window's size, before it has one of its own: US Letter's
/// 8.5 × 11, at a width that holds the Medium column with its margins.
const DOCUMENT_SIZE: (f64, f64) = (700.0, 906.0);
const DOCUMENT_MIN: (f64, f64) = (480.0, 320.0);

/// A document's window: its page, and the platform told the window is
/// the document's.
fn open(windows: &mut dyn Windows, document: DocumentRef) {
    if document.page().is_some() {
        document.show();
        return;
    }
    if let Some(extension) = document.data() {
        open_data(windows, document, &extension);
        return;
    }
    let doc = document.take_doc();
    let init = DocInit::new(doc, Shell::new(document.clone()));
    let attributes = platform::document_window(
        WindowAttributes::default()
            .with_title(document.title())
            .with_surface_size(LogicalSize::new(DOCUMENT_SIZE.0, DOCUMENT_SIZE.1))
            .with_min_surface_size(LogicalSize::new(DOCUMENT_MIN.0, DOCUMENT_MIN.1))
            .with_visible(false),
    );
    let (window, runtime) = windows.make(
        crate::page::DocumentPage,
        vec![Box::new(init.clone())],
        attributes,
    );
    let id = window.id();
    FOCUSED.set(Some(id));
    init.desk.id.set(Some(id));
    let page = Rc::new(Page::new(window.clone(), runtime, PageKind::Document(init)));
    PAGES.with_borrow_mut(|p| p.insert(id, page.clone()));
    page.equip();
    document.attach(id, &*window);
    page.place();
    page.sync();
    poll(id);
}

/// A data file's window: its page over the file's model. The platform
/// reads only text that parses (`data::model`), so a document that has
/// none to give — an untitled one — opens empty.
fn open_data(windows: &mut dyn Windows, document: DocumentRef, extension: &str) {
    let source = document.take_source();
    let model = match crate::data::model(&source, extension)
        .or_else(|_| crate::data::model("", extension))
    {
        Ok(m) => m,
        Err(e) => {
            eprintln!("{}: {e}", document.title());
            return;
        }
    };
    let init = DataInit::new(model, crate::data::Shell::new(document.clone()));
    let attributes = platform::document_window(
        WindowAttributes::default()
            .with_title(document.title())
            .with_surface_size(LogicalSize::new(DOCUMENT_SIZE.0, DOCUMENT_SIZE.1))
            .with_min_surface_size(LogicalSize::new(DOCUMENT_MIN.0, DOCUMENT_MIN.1))
            .with_visible(false),
    );
    let (window, runtime) = windows.make(
        crate::data::DataPage,
        vec![Box::new(init.clone())],
        attributes,
    );
    let id = window.id();
    FOCUSED.set(Some(id));
    let page = Rc::new(Page::new(window.clone(), runtime, PageKind::Data(init)));
    PAGES.with_borrow_mut(|p| p.insert(id, page.clone()));
    page.equip();
    document.attach(id, &*window);
    page.place();
    page.sync();
    poll(id);
}

/// Settings: a panel over the window in use, or any there is; and with none
/// open, which only a Mac app runs with, a window of its own.
fn show_settings(windows: &mut dyn Windows) {
    if let Some(p) = pages().into_iter().find(|p| p.is_settings()) {
        p.window.focus_window();
        return;
    }
    let over = last_focused()
        .and_then(page)
        .or_else(|| pages().into_iter().next());
    if let Some(p) = over {
        p.window.focus_window();
        p.show_settings();
        return;
    }
    #[cfg(target_arch = "wasm32")]
    let _ = windows;
    #[cfg(not(target_arch = "wasm32"))]
    settings_window(windows);
}

#[cfg(not(target_arch = "wasm32"))]
fn settings_window(windows: &mut dyn Windows) {
    use dioxus_native::winit::window::WindowButtons;
    let made = crate::page::Made::default();
    let attributes = WindowAttributes::default()
        .with_title("Settings")
        .with_surface_size(LogicalSize::new(crate::prefs::SIZE.0, crate::prefs::SIZE.1))
        .with_resizable(false)
        .with_enabled_buttons(WindowButtons::CLOSE);
    let (window, runtime) = windows.make(
        crate::prefs::SettingsPage,
        vec![Box::new(made.clone())],
        attributes,
    );
    let id = window.id();
    let page = Rc::new(Page::new(window, runtime, PageKind::Settings(made)));
    PAGES.with_borrow_mut(|p| p.insert(id, page.clone()));
    page.equip();
    page.place();
    poll(id);
}

/// The window goes: its page, what draws it and the window itself —
/// dropped before the platform is told, as winit asks (its issue 4135).
fn close(windows: &mut dyn Windows, id: WindowId) {
    let page = PAGES.with_borrow_mut(|p| p.remove(&id));
    windows.remove(id);
    if let Some(page) = page {
        page.closed();
    }
}
