//! A window's page — a document window's toolbar and editor, a data file's
//! editor (`data.rs`), or the Settings window — and the [`Page`] the app
//! keeps for each, through which the window's events and the menus'
//! commands reach the editor.
//!
//! A document's page is unit's [`Frame`](fn@unit::Frame): the toolbar
//! (`toolbar.rs`) along its top, on a phone the formatting tools
//! (`flower_doc_tools`) over the keyboard while it is up, and the
//! editor between them, its box ([`flower_doc_editor::Bounds`]) what the
//! frame says the bars and the window's own edges leave clear. All of it is
//! under unit's root ([`unit::UnitRoot`](fn@unit::UnitRoot)), in the
//! platform's look, whose overlay is over it for its menus and dialogs. What
//! the frame knows of the window — its safe area, which a Mac's transparent
//! title bar is part of, and a phone's keyboard — `unit-native` reads.
//!
//! With the PDF preview shown, the editor has the window's left half and
//! the pages its right; in the page view the pages are over the editor,
//! which still has the keys and the document (flower-pages, hosted by
//! `pages.rs`).
//!
//! What the menus and the toolbar show — the marks in force, the heading,
//! whether there is anything to undo — is the [`Chrome`], read off the
//! document after every turn that repainted it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use dioxus::prelude::*;
use dioxus_native::winit::event::{
    ButtonSource, ElementState, FingerId, Ime, MouseScrollDelta, PointerSource, TouchPhase,
    WindowEvent,
};
use dioxus_native::winit::keyboard::ModifiersState;
use dioxus_native::winit::window::Window;
use dioxus_vdom::{Runtime, ScopeId};
use flower_doc::{Doc, InlineMarks, LineFlow, MarkColor, View};
use flower_doc_editor::{Bounds, Editor, Host, pressed, themed, use_shared_editor};
use unit::{Frame, Insets, Keys, Look, Unit, UnitRoot, use_room, use_unit};
use unit_native::Measured;

use crate::app::{self, AppEvent};
use crate::commands::Command;
use crate::data::DataInit;
use flower_pages::{Mode, Pages};

use crate::panels::Panel;
use crate::platform::{self, DocumentRef};
use crate::shell::Shell;

/// Whether what points at the page is a finger (`unit::Density::detected`):
/// the status line gives its place to the toolbar over the keyboard.
pub fn touch() -> bool {
    unit::Density::detected() == unit::Density::Touch
}

/// What the menus and the toolbar read off a document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chrome {
    pub revision: u64,
    pub dirty: bool,
    pub source_view: bool,
    pub in_table: bool,
    pub has_selection: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// The caret's heading level, 0 in a paragraph.
    pub heading: u32,
    pub code_block: bool,
    pub verse: bool,
    pub blockquote: bool,
    /// The caret's task: none, open, done.
    pub task: Option<bool>,
    pub marks: InlineMarks,
    pub link: bool,
    /// How the caret's paragraph is set; `None` as the document's own is.
    pub align: Option<flower_doc::Align>,
    pub mark_color: Option<MarkColor>,
    pub preserve_breaks: bool,
    /// The page view or the reflowed view is shown: the window's, not the
    /// document's. The source view, beside the pages, is `source_view`.
    pub pages: bool,
    pub reflow: bool,
    /// The app's menus as of this chrome (`menus::generation`): a toolbar
    /// menu is built again when a choice it ticks, or an item it lists,
    /// changes.
    pub menus: u64,
    /// The document has frontmatter, and the window shows it in place of
    /// the document (`front.rs`): `can_undo` and `can_redo` are then the
    /// frontmatter's editor's.
    pub frontmatter: bool,
    /// The document can have frontmatter, for a template's details.
    pub details: bool,
    pub front: bool,
    /// The window holds a data file, not a document: of everything above,
    /// only `dirty`, `can_undo` and `can_redo` are read off it.
    pub data: bool,
    /// The document's name, for a phone's toolbar, which has no title bar
    /// over it.
    pub title: String,
}

impl Chrome {
    pub fn of(d: &mut Doc) -> Self {
        Self {
            revision: d.revision(),
            dirty: d.dirty,
            source_view: d.view == View::Source,
            in_table: d.caret_in_table(),
            has_selection: d.selection().is_some(),
            can_undo: d.can_undo(),
            can_redo: d.can_redo(),
            heading: d.current_heading_level().unwrap_or(0),
            code_block: d.caret_in_code_block(),
            verse: d.caret_in_verse(),
            blockquote: d.caret_in_blockquote(),
            task: d.task_checked_at_caret(),
            marks: d.active_inline_marks(),
            link: d.link_destination_at_caret().is_some(),
            align: d.alignment_at_caret(),
            mark_color: d.mark_color_at_caret(),
            preserve_breaks: d.line_flow() == LineFlow::Preserve,
            pages: false,
            reflow: false,
            menus: crate::menus::generation(),
            frontmatter: crate::front::has(d),
            details: crate::front::takes(d.format),
            front: false,
            data: false,
            title: String::new(),
        }
    }

    /// A data file's: whether it has unsaved changes, and anything to undo
    /// or redo.
    pub fn of_data(dirty: bool, can_undo: bool, can_redo: bool) -> Self {
        Self {
            dirty,
            can_undo,
            can_redo,
            menus: crate::menus::generation(),
            data: true,
            ..Default::default()
        }
    }
}

/// What a page leaves behind for the app once it has made them: its
/// [`Unit`], and for a document its editor and the signal its toolbar reads.
#[derive(Clone, Default)]
pub struct Made {
    pub unit: Rc<Cell<Option<Unit>>>,
    pub editor: Rc<RefCell<Option<Editor>>>,
    pub chrome: Rc<Cell<Option<Signal<Chrome>>>>,
    /// The panel over the page, while one is up (`panels.rs`).
    pub panel: Rc<Cell<Option<Signal<Option<Panel>>>>>,
    /// How far what the page shows keeps from the window's edges
    /// ([`KeepRoom`]).
    pub room: Rc<Cell<Insets>>,
}

/// What a document's page is made with.
#[derive(Clone)]
pub struct DocInit {
    pub doc: Rc<RefCell<Doc>>,
    pub shell: Rc<Shell>,
    pub made: Made,
    /// The pages beside the editor, or in its place; and what they ask of
    /// the window, told its id once it is made.
    pub pages: Rc<Pages>,
    pub desk: Rc<crate::pages::Desk>,
    /// The frontmatter's view, in the document's place while shown.
    pub front: Rc<crate::front::Front>,
}

impl DocInit {
    pub fn new(doc: Doc, shell: Shell) -> Self {
        let desk = Rc::new(crate::pages::Desk::default());
        Self {
            doc: Rc::new(RefCell::new(doc)),
            shell: Rc::new(shell),
            made: Made::default(),
            pages: Rc::new(Pages::new(desk.clone())),
            desk,
            front: Rc::default(),
        }
    }
}

/// A document window's page: unit's root, and the frame under it.
#[allow(non_snake_case)]
pub fn DocumentPage() -> Element {
    let init = use_context::<DocInit>();
    let chrome = use_signal(Chrome::default);
    let panel = use_signal(|| None);
    let ed = use_shared_editor(
        || init.doc.clone(),
        || init.shell.look(),
        || init.shell.clone() as Rc<dyn Host>,
    );
    use_hook(|| {
        // A finger's menu is the page's own, asked for by the editor.
        ed.set_touch_menu(true);
        // On a phone there is no caret until a tap raises the keyboard.
        #[cfg(target_arch = "wasm32")]
        ed.set_idle(platform::idle());
        *init.made.editor.borrow_mut() = Some(ed.clone());
        init.made.chrome.set(Some(chrome));
        init.made.panel.set(Some(panel));
    });
    let appearance = app::settings().appearance;
    let look = look();
    rsx! {
        UnitRoot { keys: Keys::Host, appearance: unit_appearance(appearance),
            theme: look.theme, accent: look.accent, presents: look.presents,
            KeepUnit { cell: init.made.unit.clone() }
            Framed { ed: Shared(ed), chrome }
            crate::panels::Panels { panel }
        }
    }
}

/// The page's editor, as a component is given it: one for the page's life.
#[derive(Clone)]
struct Shared(Editor);

impl PartialEq for Shared {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// The document in its frame: every tool along the top where there is room,
/// and on a phone the formatting tools over the keyboard while it is up.
#[component]
fn Framed(ed: Shared, chrome: Signal<Chrome>) -> Element {
    use crate::toolbar::{Bar, Part};
    let init = use_context::<DocInit>();
    let window = use_unit().window();
    let phone = window.touch && !window.is_wide();
    // The keyboard's tools, while it types into the text: not the source's
    // spelling, nor the frontmatter shown in the text's place.
    let formats = phone && window.keyboard > 0.0 && {
        let c = chrome.read();
        !c.source_view && !c.front
    };
    // What the row takes, less what the frame adds for a bar's margins.
    let foot_height =
        flower_doc_tools::STRIP_H - look().theme.bar_covers(unit::Density::Touch, 0.0);
    let appearance = app::settings().appearance;
    let bar = |part| {
        let (ed, chrome) = (ed.0.clone(), chrome.read().clone());
        rsx! { Bar { ed, chrome, part } }
    };
    rsx! {
        style { {crate::toolbar::CSS} }
        style { {flower_doc_tools::CSS} }
        Frame { scrolls: false, foot_height,
            top: bar(if phone { Part::Top } else { Part::Whole }),
            foot: formats.then(|| rsx! { Formatting { ed: ed.clone(), chrome } }),
            KeepRoom { room: init.made.room.clone() }
            Document { ed: ed.clone() }
            style { {themed(flower_pages::CSS, appearance)} }
            flower_pages::PagesPane { pages: init.pages.clone() }
            if chrome.read().front {
                crate::front::Pane {}
            }
        }
    }
}

/// The row of formatting tools over a phone's keyboard, at the frame's foot,
/// drawn again as the caret moves into something else. What it asks of the
/// app goes the way a menu's command does.
#[component]
fn Formatting(ed: Shared, chrome: Signal<Chrome>) -> Element {
    use flower_doc_tools::{FormatStrip, Hands, SharedDoc};
    let id = dioxus_native::use_window().id();
    // Drawn whenever this is, which is as the chrome changes.
    let drawing = use_hook(|| Rc::new(Cell::new(0_u64)));
    chrome.read();
    drawing.set(drawing.get() + 1);
    let post = move |c: Command| app::post(AppEvent::Command(id, c));
    let hands = Hands {
        on_change: use_callback(move |()| app::post(AppEvent::Refresh(id))),
        on_link: use_callback(move |()| post(Command::Link)),
        on_photo: Some(use_callback(move |()| post(Command::InsertImage))),
        on_paste: use_callback(move |()| {
            post(Command::chord(
                "v",
                dioxus::html::Code::KeyV,
                crate::commands::CMD,
            ))
        }),
        on_lower: use_callback(move |()| {
            app::on_turn(move || {
                if let Some(page) = app::page(id) {
                    platform::lower_keyboard(&page);
                }
            })
        }),
        extras: Vec::new(),
        on_extra: use_callback(|_| ()),
    };
    rsx! {
        FormatStrip { doc: SharedDoc(ed.0.shared_doc()), bottom: 0.0, hands, drawing: drawing.get() }
    }
}

/// The editor, in a component of its own: a keystroke draws it again, and
/// not the bars beside it.
#[component]
fn Document(ed: Shared) -> Element {
    ed.0.render()
}

/// The platform's look, on the document's paper: the editor's own ground, in
/// place of the platform's for a window.
fn look() -> Look {
    let mut look = Look::platform();
    look.theme.light.bg = "var(--flower-bg)";
    look.theme.dark.bg = "var(--flower-bg)";
    look
}

/// The reader's appearance, as unit's root is told it. A forced one cannot
/// go through `prefers-color-scheme` (`flower_doc_editor::themed` says why).
pub fn unit_appearance(a: flower_doc_editor::Appearance) -> unit::Appearance {
    match a {
        flower_doc_editor::Appearance::System => unit::Appearance::System,
        flower_doc_editor::Appearance::Light => unit::Appearance::Light,
        flower_doc_editor::Appearance::Dark => unit::Appearance::Dark,
    }
}

#[derive(Props, Clone)]
pub struct KeepUnitProps {
    cell: Rc<Cell<Option<Unit>>>,
}

impl PartialEq for KeepUnitProps {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.cell, &other.cell)
    }
}

/// Hands the page's [`Unit`] to the app, which gives it the window's keys
/// first, and gives it the system's clipboard for a dialog's field.
#[allow(non_snake_case)]
pub fn KeepUnit(props: KeepUnitProps) -> Element {
    let unit = use_unit();
    use_hook(|| {
        unit.set_clipboard(Rc::new(crate::shell::SystemClipboard));
        props.cell.set(Some(unit));
    });
    rsx! {}
}

#[derive(Props, Clone)]
pub struct KeepRoomProps {
    room: Rc<Cell<Insets>>,
}

impl PartialEq for KeepRoomProps {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.room, &other.room)
    }
}

/// Keeps how much of the page the bars, the window's edges and the keyboard
/// cover for the app, which places what it draws itself by it
/// ([`Page::place`]), and has it placed again as that changes.
#[allow(non_snake_case)]
pub fn KeepRoom(props: KeepRoomProps) -> Element {
    let room = use_room();
    let id = dioxus_native::use_window().id();
    if props.room.replace(room) != room {
        app::on_turn(move || {
            if let Some(page) = app::page(id) {
                page.place();
            }
        });
    }
    rsx! {}
}

/// What a window shows.
pub enum PageKind {
    Document(DocInit),
    /// A data file's window.
    Data(DataInit),
    /// The Settings window, where there is no other to be over, and its
    /// overlay once made.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Settings(Made),
}

/// A window the app has open, and what it shows.
pub struct Page {
    pub window: Arc<dyn Window>,
    runtime: Rc<Runtime>,
    pub kind: PageKind,
    /// The chrome as last read, for the system's menus.
    chrome: RefCell<Option<Chrome>>,
    /// The revision the platform was last told was an edit.
    reported: Cell<u64>,
    /// An input method's composition is in progress: what it commits is
    /// not typing the spelling checker substitutes after.
    composing: Cell<bool>,
    /// What unit was last told of the window ([`Page::tell`]).
    told: Cell<Option<Measured>>,
    /// Where the pointer last was, in the page's CSS pixels.
    pointer: Cell<Option<(f64, f64)>>,
    /// A touchpad's scroll under way, for the throw it leaves, and the view
    /// its fingers hold.
    touchpad: RefCell<Touchpad>,
    held: Cell<Option<Held>>,
    /// The fingers on the page, and what they are doing to the pages.
    fingers: RefCell<Fingers>,
    /// The finger that holds one of the selection's handles on the pages,
    /// and how far below the middle of the handle's line it came down.
    grip: Cell<Option<(FingerId, f64)>>,
    /// When the page was made: what the wheel's times count from.
    since: flower_doc_editor::clock::Instant,
}

impl Page {
    pub fn new(window: Arc<dyn Window>, runtime: Rc<Runtime>, kind: PageKind) -> Self {
        Self {
            window,
            runtime,
            kind,
            chrome: RefCell::default(),
            reported: Cell::new(0),
            composing: Cell::new(false),
            told: Cell::new(None),
            pointer: Cell::new(None),
            touchpad: RefCell::default(),
            fingers: RefCell::default(),
            grip: Cell::new(None),
            held: Cell::new(None),
            since: flower_doc_editor::clock::Instant::now(),
        }
    }

    pub fn is_settings(&self) -> bool {
        matches!(self.kind, PageKind::Settings(_))
    }

    fn init(&self) -> Option<&DocInit> {
        match &self.kind {
            PageKind::Document(i) => Some(i),
            PageKind::Data(_) | PageKind::Settings(_) => None,
        }
    }

    /// What a data file's page was made with.
    fn data(&self) -> Option<&DataInit> {
        match &self.kind {
            PageKind::Data(d) => Some(d),
            _ => None,
        }
    }

    fn made(&self) -> &Made {
        match &self.kind {
            PageKind::Document(i) => &i.made,
            PageKind::Data(d) => &d.made,
            PageKind::Settings(m) => m,
        }
    }

    /// The platform's document this window shows: a document's or a data
    /// file's.
    pub fn document(&self) -> Option<&DocumentRef> {
        match &self.kind {
            PageKind::Document(i) => Some(&i.shell.document),
            PageKind::Data(d) => Some(&d.shell.document),
            PageKind::Settings(_) => None,
        }
    }

    /// The frontmatter's editor, while the window shows it in the
    /// document's place: the keys and the pointer are then its own.
    fn front(&self) -> Option<flower_data_editor::Editor> {
        let front = &self.init()?.front;
        if !front.shown.get() {
            return None;
        }
        front.editor.borrow().clone()
    }

    /// Settings, over the page; the window that is Settings has them up.
    pub fn show_settings(&self) {
        self.open_panel(Panel::Settings);
    }

    /// Put `panel` up over the document.
    fn open_panel(&self, panel: Panel) {
        if let Some(mut s) = self.made().panel.get() {
            self.in_scope(|| s.set(Some(panel)));
        }
    }

    /// Whether a panel is up: the pointer and the keys are its own, and the
    /// document under it hears of neither.
    fn panelled(&self) -> bool {
        self.made()
            .panel
            .get()
            .is_some_and(|s| self.in_scope(|| s.peek().is_some()))
    }

    /// Show the document's frontmatter in its place, or the document again.
    fn toggle_front(&self) {
        let Some(init) = self.init() else { return };
        if init.front.shown.get() {
            self.hide_front();
            return;
        }
        match self.with_doc(|d| init.front.prepare(d)) {
            Some(Ok(())) => {
                init.front.shown.set(true);
                init.shell.stale.set(true);
                app::poll(self.window.id());
            }
            Some(Err(e)) => self.say(&e),
            None => {}
        }
    }

    /// The document again, drawn as the frontmatter's edits left it.
    fn hide_front(&self) {
        let Some(init) = self.init() else { return };
        if !init.front.shown.get() {
            return;
        }
        init.front.hide();
        init.shell.stale.set(true);
        self.with_editor(|ed, _| ed.refresh());
    }

    /// A data file's editor, if the page has made it.
    pub fn data_editor(&self) -> Option<flower_data_editor::Editor> {
        self.data()?.editor.borrow().clone()
    }

    /// Run `f` on a data file's editor, inside its runtime.
    pub fn with_data<R>(&self, f: impl FnOnce(&flower_data_editor::Editor) -> R) -> Option<R> {
        let ed = self.data_editor()?;
        Some(self.in_scope(|| f(&ed)))
    }

    /// Whether what the window shows has unsaved changes; `None` for
    /// Settings, or while the editor has its document borrowed. Asked where
    /// the app itself asks before closing; on the Mac, AppKit does.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub fn dirty(&self) -> Option<bool> {
        match &self.kind {
            PageKind::Document(_) => self.with_doc(|d| d.dirty),
            PageKind::Data(_) => self.data_editor().map(|ed| ed.model().dirty),
            PageKind::Settings(_) => None,
        }
    }

    pub fn shell(&self) -> Option<&Rc<Shell>> {
        self.init().map(|i| &i.shell)
    }

    /// A document's pages, beside its editor or in its place.
    pub fn pages(&self) -> Option<&Rc<Pages>> {
        self.init().map(|i| &i.pages)
    }

    /// The editor, if the page has made it.
    pub fn editor(&self) -> Option<Editor> {
        self.init()?.made.editor.borrow().clone()
    }

    /// The page's [`Unit`], once made.
    pub fn unit(&self) -> Option<Unit> {
        self.made().unit.get()
    }

    /// Where a finger's menu opens clear of: the selection's left, its top
    /// and its bottom in the page, or the caret's with none, as the pages
    /// or the editor draw it. `None` under a mouse, whose menu opens at the
    /// pointer, and where neither is in view.
    pub fn touched(&self) -> Option<(f64, f64, f64)> {
        let ed = self.editor()?;
        if !ed.touching() {
            return None;
        }
        let (_, height) = self.size();
        let room = self.room();
        let within = |(x, top, bottom): (f64, f64, f64)| {
            (bottom > room.top && top < height - room.bottom).then_some((x, top, bottom))
        };
        if let Some(on) = self.pages().and_then(|p| p.selection_area()) {
            return within(on);
        }
        let (lo, hi) = self.with_doc(|d| d.selection().unwrap_or((d.caret, d.caret)))?;
        let (x, top, _, _) = ed.rect_of(lo, lo)?;
        let (_, y, _, h) = ed.rect_of(hi, hi)?;
        within((x, top, y + h))
    }

    /// Where the pointer last was over the page, in CSS pixels.
    pub fn pointer(&self) -> Option<(f64, f64)> {
        self.pointer.get()
    }

    /// Run `f` inside the page's Dioxus runtime, where signals can be
    /// written and tasks spawned; the page is polled after.
    pub fn in_scope<R>(&self, f: impl FnOnce() -> R) -> R {
        let r = self.runtime.in_scope(ScopeId::ROOT, f);
        app::poll(self.window.id());
        r
    }

    /// Run `f` on the editor, inside its runtime.
    pub fn with_editor<R>(&self, f: impl FnOnce(&Editor, &Shell) -> R) -> Option<R> {
        let ed = self.editor()?;
        let shell = self.shell()?.clone();
        Some(self.in_scope(|| f(&ed, &shell)))
    }

    /// Read or change the document; `None` without one, or while the
    /// editor has it borrowed this instant.
    pub fn with_doc<R>(&self, f: impl FnOnce(&mut Doc) -> R) -> Option<R> {
        let mut d = self.init()?.doc.try_borrow_mut().ok()?;
        Some(f(&mut d))
    }

    /// Say `message` in the status line.
    pub fn say(&self, message: &str) {
        let m = message.to_string();
        if self.data().is_some() {
            self.with_data(|ed| {
                ed.model().set_status(m);
                ed.refresh();
            });
            return;
        }
        self.with_editor(|ed, _| {
            ed.doc().status = Some(m);
            ed.refresh();
        });
    }

    /// The chrome as last read.
    pub fn chrome(&self) -> Option<Chrome> {
        self.chrome.borrow().clone()
    }

    /// A window event, before Blitz sees it: whether the page took it.
    /// The page's controls have the keys first — an open menu or dialog,
    /// then a control the keys were given to by a press or Tab — and the
    /// input method's text while a menu or dialog is open; a text field of
    /// the page's own types through Blitz; then a document's editor, which
    /// reads keys from winit rather than Blitz (the widget's `keys.rs` says
    /// why). The rest the editor reads and Blitz has too.
    pub fn window_event(&self, event: &WindowEvent, mods: ModifiersState) -> bool {
        if !matches!(
            event,
            WindowEvent::KeyboardInput { .. }
                | WindowEvent::Ime(_)
                | WindowEvent::SurfaceResized(_)
        ) && self.panelled()
        {
            return false;
        }
        if let Some(taken) = self.finger(event) {
            return taken;
        }
        match event {
            WindowEvent::KeyboardInput { event: key, .. } => {
                let Some((k, code, m)) = pressed(key, mods) else {
                    return true;
                };
                // A tab's canvas has the keys only while a text field of
                // the page's own is typed in, or just after: the chords are
                // the keyboard's own, and the keys go back to the page's
                // field once that field is done with them.
                #[cfg(target_arch = "wasm32")]
                let m = {
                    if !self.unit().is_some_and(|u| u.typing()) {
                        platform::focus_field();
                    }
                    platform::app_mods(&code, m)
                };
                let typed =
                    (key.state == ElementState::Pressed && !mods.meta_key() && !mods.control_key())
                        .then(|| key.text.as_ref().map(|t| t.to_string()))
                        .flatten();
                self.key(k, code, m, typed).is_some()
            }
            WindowEvent::Ime(ime) => {
                if let (Ime::Commit(text), Some(unit)) = (ime, self.unit().filter(Unit::is_open))
                    && self.in_scope(|| unit.text(text))
                {
                    return true;
                }
                if self.unit().is_some_and(|u| u.typing()) {
                    return false;
                }
                if let Some(front) = self.front() {
                    self.in_scope(|| front.window_event(event));
                    return true;
                }
                if self.data().is_some() {
                    self.with_data(|ed| ed.window_event(event));
                    return true;
                }
                if self.init().is_none() {
                    return true;
                }
                let commit = match ime {
                    Ime::Preedit(text, _) => {
                        self.composing.set(!text.is_empty());
                        None
                    }
                    Ime::Commit(text) => (!self.composing.replace(false)).then(|| text.clone()),
                    _ => None,
                };
                self.with_editor(|ed, _| ed.window_event(event));
                if let Some(t) = commit {
                    platform::spelling::after_typing(self, &t);
                }
                true
            }
            // The frontmatter is over the document: what the pointer does is
            // its own, and the document hears only of the window's size.
            WindowEvent::SurfaceResized(_) if self.front().is_some() => {
                self.with_editor(|ed, _| ed.window_event(event));
                if let Some(front) = self.front() {
                    self.in_scope(|| front.window_event(event));
                }
                false
            }
            WindowEvent::PinchGesture { .. } | WindowEvent::TouchpadPressure { .. }
                if self.front().is_some() =>
            {
                false
            }
            WindowEvent::MouseWheel { .. }
            | WindowEvent::PointerMoved { .. }
            | WindowEvent::PointerButton { .. }
            | WindowEvent::PointerEntered { .. }
            | WindowEvent::PointerLeft { .. }
                if self.front().is_some() =>
            {
                if let WindowEvent::PointerMoved { position, .. } = event {
                    let s = self.window.scale_factor();
                    self.pointer.set(Some((position.x / s, position.y / s)));
                }
                if let Some(front) = self.front() {
                    self.in_scope(|| front.window_event(event));
                }
                false
            }
            // A trackpad's pinch, over the pages: they zoom about the
            // pointer.
            WindowEvent::PinchGesture { delta, .. } => self
                .pages()
                .is_some_and(|p| p.pinch(*delta, self.pointer())),
            // A data file's panes scroll by the wheel themselves.
            WindowEvent::MouseWheel { .. } if self.data().is_some() => {
                self.with_data(|ed| ed.window_event(event));
                false
            }
            WindowEvent::MouseWheel { delta, phase, .. } => self.touchpad(delta, *phase),
            // A force click: the trackpad's Look Up, where the system gives
            // Look Up to one.
            WindowEvent::TouchpadPressure { stage, .. } => {
                if *stage == 2 && self.init().is_some() {
                    platform::lookup::force_click(self);
                }
                false
            }
            WindowEvent::PointerMoved { position, .. } => {
                let s = self.window.scale_factor();
                self.pointer.set(Some((position.x / s, position.y / s)));
                self.with_editor(|ed, _| ed.window_event(event));
                self.with_data(|ed| ed.window_event(event));
                false
            }
            _ => {
                self.with_editor(|ed, _| ed.window_event(event));
                self.with_data(|ed| ed.window_event(event));
                false
            }
        }
    }

    /// A key pressed, from the window — or, in a browser tab, from the
    /// page's text field, which has the keyboard there (`platform/web`).
    /// `None` if it is not the page's to take: a text field of the page's
    /// own types through Blitz, and the Settings window has no keys.
    /// Otherwise whether anything took it, which a tab asks so that the
    /// browser keeps the keys nothing here answers (⌘R, ⌘L).
    ///
    /// The page's controls have the key first — an open menu or dialog, then
    /// a control the keys were given to by a press or Tab; then the
    /// frontmatter's editor or a data file's; then a document's commands
    /// where there is no menu bar to take their keys, and its editor.
    /// `typed` is the text the key typed, for the spelling checker.
    pub fn key(
        &self,
        k: dioxus::html::Key,
        code: dioxus::html::Code,
        m: dioxus::html::Modifiers,
        typed: Option<String>,
    ) -> Option<bool> {
        if let Some(unit) = self.unit() {
            if (unit.is_open() || unit.focused().is_some()) && self.in_scope(|| unit.key(&k, m)) {
                return Some(true);
            }
            if unit.typing() {
                return None;
            }
        }
        if self.panelled() {
            return Some(true);
        }
        if let Some(front) = self.front() {
            if !platform::shortcut(self, &code, m) {
                self.in_scope(|| front.key(k, code, as_command(m)));
            }
            return Some(true);
        }
        if self.data().is_some() {
            // Where there is no menu bar, the keys of its commands; the
            // rest are the editor's.
            if !platform::shortcut(self, &code, m) {
                self.with_data(|ed| ed.key(k, code, as_command(m)));
            }
            return Some(true);
        }
        self.init()?;
        // Where there is no menu bar, the keys of its commands.
        if platform::shortcut(self, &code, m) {
            return Some(true);
        }
        let taken = self
            .with_editor(|ed, shell| shell.key_taken(ed, k, code, m))
            .unwrap_or(false);
        if let Some(t) = typed {
            platform::spelling::after_typing(self, &t);
        }
        Some(taken)
    }

    /// A touchpad's scroll, which the page takes from Blitz where the
    /// system says when the fingers come down and lift (Wayland, not X11):
    /// the view under the pointer, the editor or the pages, follows the
    /// fingers, stretching past either end as a phone's does, and as they
    /// lift carries on, or springs back to the end it was pulled past. Off
    /// the Mac, whose system does all of this itself. A wheel's notch stops
    /// a throw under way, and Blitz scrolls by it. Whether the page took the
    /// event.
    fn touchpad(&self, delta: &MouseScrollDelta, phase: TouchPhase) -> bool {
        // Nor in a browser tab, whose wheel is the browser.s.
        if cfg!(any(target_os = "macos", target_arch = "wasm32")) {
            return false;
        }
        let now = self.since.elapsed().as_secs_f64() * 1000.0;
        let scale = self.window.scale_factor();
        // A wheel's notch counts in lines; a touchpad's travel in pixels.
        let (dx, dy) = match delta {
            MouseScrollDelta::PixelDelta(d) => (d.x / scale, Some(d.y / scale)),
            _ => (0.0, None),
        };
        let wheeled = self.touchpad.borrow_mut().wheel(now, dy, phase);
        match wheeled {
            Wheeled::Notch => {
                self.stop_throws();
                false
            }
            Wheeled::Begin(travelled) => {
                self.stop_throws();
                let pages = self
                    .pointer()
                    .zip(self.pages())
                    .is_some_and(|(at, p)| p.under(at));
                let from = if pages {
                    self.pages().map_or(0.0, |p| p.peek(|v| v.scroll.y))
                } else {
                    self.editor().map_or(0.0, |ed| ed.top())
                };
                self.held.set(Some(Held { pages, from }));
                self.pull(travelled, dx);
                self.settle_after_pause(now);
                true
            }
            Wheeled::Pull(travelled) => {
                if self.held.get().is_none() {
                    return false;
                }
                self.pull(travelled, dx);
                self.settle_after_pause(now);
                true
            }
            Wheeled::Throw(vel) => {
                let Some(held) = self.held.take() else {
                    return false;
                };
                if let (true, Some(p)) = (held.pages, self.pages()) {
                    p.fling(vel);
                } else {
                    self.with_editor(|ed, _| ed.start_glide(vel));
                }
                true
            }
            Wheeled::Ignored => false,
        }
    }

    /// A finger on the pages, which are drawn over the editor and hear no
    /// finger of their own: one drags them, past either end as a phone's
    /// view stretches, and leaves them moving as it lifts; two pinch them,
    /// zooming about the point between the fingers and carrying it along. A
    /// finger that stays where it came down is a tap, which Blitz makes the
    /// click the pages place the caret by. `None` for any other event, and
    /// for a finger that came down anywhere else: the editor's, as its own
    /// `touch.rs` reads it. Otherwise whether the page took the event from
    /// Blitz, which it does not: Blitz tells a tap from a drag by seeing
    /// both.
    fn finger(&self, event: &WindowEvent) -> Option<bool> {
        let s = self.window.scale_factor();
        let (id, at, pressed, primary) = match event {
            WindowEvent::PointerButton {
                state,
                position,
                primary,
                button: ButtonSource::Touch { finger_id, .. },
                ..
            } => (*finger_id, position, Some(state.is_pressed()), *primary),
            WindowEvent::PointerMoved {
                position,
                source: PointerSource::Touch { finger_id, .. },
                ..
            } => (*finger_id, position, None, false),
            _ => return None,
        };
        let at = (at.x / s, at.y / s);
        if self.front().is_some() {
            return None;
        }
        // Under an open menu or dialog a finger is the menu's: it scrolls a
        // long one, and neither the pages nor the editor behind it.
        if self.unit().is_some_and(|u| u.is_open()) {
            *self.fingers.borrow_mut() = Fingers::default();
            self.held.set(None);
            return Some(false);
        }
        // Where a menu the finger calls up opens.
        if pressed.is_some() {
            self.pointer.set(Some(at));
        }
        let pages = self.pages()?.clone();
        // A finger on one of the selection's handles, which the pages draw
        // over the editor's, drags that end of it; lifted, the editor asks
        // for the menu. A first finger down again is a new one, whatever
        // lift the system kept.
        if pressed == Some(true) && primary {
            self.grip.set(None);
        }
        if let Some((holds, dy)) = self.grip.get() {
            if holds == id && pressed.is_none() {
                if let Some(to) = pages.offset_at((at.0, at.1 - dy)) {
                    self.with_editor(|ed, _| ed.drag_grip_to(to));
                    self.window.request_redraw();
                }
            } else if holds == id {
                self.grip.set(None);
                self.with_editor(|ed, _| ed.window_event(event));
            }
            return Some(false);
        }
        if pressed == Some(true)
            && let Some((end, dy)) = pages.grip_at(at)
            && self.with_editor(|ed, _| ed.take_grip(end)) == Some(true)
        {
            self.stop_throws();
            self.grip.set(Some((id, dy)));
            return Some(false);
        }
        let now = flower_doc_editor::clock::ms();
        // The pages are drawn on under a phone's foot bar, which has its own.
        let on_pages = pages.under(at) && at.1 < self.size().1 - self.room().bottom;
        let heard = self
            .fingers
            .borrow_mut()
            .hear(id, at, pressed, primary, on_pages, now);
        // The editor under the pages hears a finger of theirs come down and
        // lift, and nothing between: that its taps are a finger's, that a
        // glide of its own stops, and how long the finger stayed.
        if pressed.is_some() && heard != Fingered::Editors {
            self.with_editor(|ed, _| ed.window_event(event));
        }
        match heard {
            Fingered::Editors => return None,
            Fingered::Quiet => {}
            Fingered::Hold => {
                self.pointer.set(Some(at));
                self.stop_throws();
                let from = pages.peek(|v| v.scroll.y);
                self.held.set(Some(Held { pages: true, from }));
            }
            Fingered::Pull(dy, dx) => {
                self.pointer.set(Some(at));
                self.pull(dy, dx);
            }
            Fingered::Lift(vel) => {
                if let (Some(_), Some(vel)) = (self.held.take(), vel) {
                    pages.fling(vel);
                }
            }
            Fingered::Pinch => self.held.set(None),
            Fingered::Spread { delta, at, by } => {
                self.pointer.set(Some(at));
                pages.pinch(delta, Some(at));
                // And the point between the fingers carries the pages.
                pages.with_view(|mut v| {
                    let mut v = v.write();
                    let ((x0, x1), (y0, y1)) = v.scroll.range();
                    v.scroll.x = (v.scroll.x - by.0).clamp(x0, x1);
                    v.scroll.y = (v.scroll.y - by.1).clamp(y0, y1);
                });
            }
            // Back inside their ends, if the pinch left them past one.
            Fingered::Release => pages.fling(0.0),
        }
        Some(false)
    }

    /// A scroll that has gone quiet since `at` (milliseconds) by the time a
    /// pause is over has ended, whether or not the system said so: the view
    /// it pulled past an end springs back, with no throw.
    fn settle_after_pause(&self, at: f64) {
        let id = self.window.id();
        self.in_scope(|| {
            spawn(async move {
                let wait = std::time::Duration::from_millis(PAUSE as u64 + 10);
                flower_doc_editor::clock::sleep(wait).await;
                let Some(page) = app::page(id) else { return };
                if page.touchpad.borrow().last != at || page.held.get().is_none() {
                    return;
                }
                page.touchpad.borrow_mut().down = false;
                let held = page.held.take().expect("checked above");
                if let (true, Some(p)) = (held.pages, page.pages()) {
                    p.fling(0.0);
                } else {
                    page.with_editor(|ed, _| ed.start_glide(0.0));
                }
            });
        });
    }

    /// The view the fingers hold, moved `travelled` CSS pixels (positive
    /// toward the top) from where they came down: past either end, the
    /// rubber band's share of it. The pages move across by `dx` too, within
    /// their ends.
    fn pull(&self, travelled: f64, dx: f64) {
        let Some(held) = self.held.get() else { return };
        let raw = held.from - travelled;
        if let (true, Some(p)) = (held.pages, self.pages()) {
            p.with_view(|mut v| {
                let mut v = v.write();
                let ((x0, x1), (lo, hi)) = v.scroll.range();
                let d = v.scroll.view.1;
                v.scroll.y = unit::scroll::rubber(raw, lo, hi, d);
                v.scroll.x = (v.scroll.x - dx).clamp(x0, x1);
            });
        } else {
            self.with_editor(|ed, _| {
                let max = ed.max_top().max(0.0);
                ed.scroll_to(unit::scroll::rubber(raw, 0.0, max, ed.bounds().height));
            });
        }
    }

    /// Stop a throw under way, the editor's or the pages'.
    fn stop_throws(&self) {
        if let Some(p) = self.pages() {
            p.stop_fling();
        }
        self.with_editor(|ed, _| ed.stop_glide());
    }

    /// After Blitz has had an event: what it changed of the window, unit is
    /// told, and a new size moves the editor's box.
    pub fn after_event(&self, event: &WindowEvent) {
        match event {
            WindowEvent::SurfaceResized(_) => {
                self.tell();
                self.place();
            }
            WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::ThemeChanged(_)
            | WindowEvent::Focused(_) => self.tell(),
            // A phone's new safe area comes as a redraw alone.
            WindowEvent::RedrawRequested if cfg!(target_os = "ios") => self.tell(),
            _ => {}
        }
    }

    /// Give the page's unit what it asks of a host, once.
    pub fn equip(&self) {
        if let Some(unit) = self.unit() {
            self.in_scope(|| unit_native::equip(unit, &*self.window));
        }
        self.tell();
    }

    /// Tell the page's unit what it goes by of the window, if any of it has
    /// changed: its size and safe area, the keyboard over it, and the
    /// system's appearance.
    pub fn tell(&self) {
        let now = unit_native::measure(&*self.window);
        if self.told.replace(Some(now)) == Some(now) {
            return;
        }
        if let Some(unit) = self.unit() {
            self.in_scope(|| now.tell(unit));
        }
    }

    /// The window's size in CSS pixels.
    pub fn size(&self) -> (f64, f64) {
        let size = self.window.surface_size();
        let s = self.window.scale_factor();
        (size.width as f64 / s, size.height as f64 / s)
    }

    /// How far what the page shows keeps from the window's edges: clear of
    /// the bars, the safe area and the keyboard.
    pub fn room(&self) -> Insets {
        self.made().room.get()
    }

    /// Put the editor's box where the bars leave the window clear, less the
    /// PDF preview's width.
    pub fn place(&self) {
        let (w, h) = self.size();
        let room = self.room();
        let bounds = flower_data_editor::Bounds {
            top: room.top,
            bottom: room.bottom,
        };
        if let Some(front) = self.front() {
            self.in_scope(|| front.set_bounds(bounds));
        }
        self.with_data(|ed| ed.set_bounds(bounds));
        let pane = self.pages().map_or(0.0, |p| p.place());
        self.with_editor(|ed, _| {
            ed.set_bounds(Some(Bounds {
                left: room.left,
                top: room.top,
                width: (w - room.left - room.right - pane).max(0.0),
                height: (h - room.top - room.bottom).max(0.0),
            }))
        });
    }

    /// Bring the chrome up to date with the document, if a repaint since
    /// the last time may have changed it; and tell the platform of an edit.
    pub fn sync(&self) {
        if self.data().is_some() {
            self.sync_data();
            return;
        }
        let Some(init) = self.init() else { return };
        if !init.shell.stale.replace(false) {
            return;
        }
        let t0 = flower_doc_editor::clock::Instant::now();
        // Under a finger there is no status line to say what the document
        // has to say: a toast says it.
        let read = self.with_doc(|d| {
            let said = if touch() { d.status.take() } else { None };
            (Chrome::of(d), said)
        });
        let Some((mut chrome, said)) = read else {
            init.shell.stale.set(true);
            return;
        };
        if let (Some(said), Some(unit)) = (said, self.unit()) {
            let toast = unit::Toast::new(said).lasts(std::time::Duration::from_secs(4));
            self.in_scope(|| unit.toast(toast));
        }
        chrome.title = init.shell.document.title();
        let t_chrome = t0.elapsed();
        // ⌘E, or the editor's own command, turns the source view on or off:
        // the window shows it beside the pages, or goes back.
        init.pages.follow(chrome.source_view);
        chrome.pages = init.pages.mode() == Mode::Pages;
        chrome.reflow = init.pages.mode() == Mode::Reflow;
        // The frontmatter went, by an edit to the source or a file read
        // again: so does its view.
        if init.front.shown.get() && !chrome.frontmatter {
            init.front.hide();
        }
        chrome.front = init.front.shown.get();
        // One view is shown: the frontmatter, or one of the document's.
        if chrome.front {
            chrome.pages = false;
            chrome.reflow = false;
        }
        if let Some(front) = self.front() {
            let m = front.model();
            chrome.can_undo = m.history_len() > 0;
            chrome.can_redo = m.redo_len() > 0;
        }
        init.pages.update();
        if chrome.dirty && chrome.revision != self.reported.get() {
            self.reported.set(chrome.revision);
            init.shell.document.edited();
        } else if !chrome.dirty {
            init.shell.document.clean();
        }
        let t_update = t0.elapsed();
        platform::spelling::changed(self, &chrome);
        flower_doc_editor::trace(|| {
            format!(
                "sync: chrome {t_chrome:.1?}, pages {t_update:.1?}, all {:.1?}",
                t0.elapsed()
            )
        });
        if self.chrome.borrow().as_ref() == Some(&chrome) {
            return;
        }
        *self.chrome.borrow_mut() = Some(chrome.clone());
        if let Some(mut sig) = init.made.chrome.get() {
            self.in_scope(|| sig.set(chrome));
        }
    }

    /// A data file's half of [`sync`](Self::sync): the platform told of an
    /// edit, or that the file is clean again, and the menus what there is
    /// to undo.
    fn sync_data(&self) {
        let Some(init) = self.data() else { return };
        if !init.shell.stale.replace(false) {
            return;
        }
        let Some(ed) = self.data_editor() else {
            init.shell.stale.set(true);
            return;
        };
        let (dirty, seq, chrome) = {
            let m = ed.model();
            let chrome = Chrome::of_data(m.dirty, m.history_len() > 0, m.redo_len() > 0);
            (m.dirty, m.edit_seq(), chrome)
        };
        if dirty && seq != self.reported.get() {
            self.reported.set(seq);
            init.shell.document.edited();
        } else if !dirty {
            init.shell.document.clean();
        }
        *self.chrome.borrow_mut() = Some(chrome);
    }

    /// The source for the platform to write, and the document clean as of
    /// it; `None` if the editor has it borrowed this instant. The Mac's
    /// document system asks for it; Linux's saves through flower-doc instead.
    pub fn source_to_save(&self) -> Option<String> {
        if let Some(init) = self.data() {
            let ed = self.data_editor()?;
            let source = {
                let mut m = ed.model();
                let source = m.source_snapshot();
                m.mark_saved();
                source
            };
            init.shell.stale.set(true);
            app::post(AppEvent::Refresh(self.window.id()));
            // Once it is written: it may be a template's.
            #[cfg(not(target_arch = "wasm32"))]
            app::on_turn(crate::templates::look_again);
            return Some(source);
        }
        let source = self.with_doc(|d| {
            d.dirty = false;
            d.source.clone()
        })?;
        if let Some(s) = self.shell() {
            s.stale.set(true);
        }
        app::post(AppEvent::Refresh(self.window.id()));
        Some(source)
    }

    /// The window came forward: the document looks at its file, where the
    /// platform leaves that to the app.
    pub fn focused(&self) {
        #[cfg(not(target_arch = "wasm32"))]
        crate::templates::look_again();
        if let Some(document) = self.document() {
            document.focused(self);
        }
    }

    /// Redraw: the status line says what changed outside the editor.
    pub fn refresh(&self) {
        self.with_editor(|ed, _| ed.refresh());
        self.with_data(|ed| ed.refresh());
    }

    /// The document read its file again.
    pub fn reload(&self, source: String) {
        if let Some(init) = self.data() {
            // A file changed into text that does not parse is not taken:
            // the window keeps what it has, and says why.
            let read = init
                .shell
                .document
                .data()
                .ok_or_else(|| "not a data file".to_string())
                .and_then(|ext| crate::data::model(&source, &ext));
            self.with_data(|ed| match read {
                Ok(model) => ed.install(model),
                Err(e) => {
                    ed.model().set_status(format!("not reloaded: {e}"));
                    ed.refresh();
                }
            });
            return;
        }
        let Some(init) = self.init() else { return };
        self.hide_front();
        let mut doc = init.shell.document.take_doc_from(source);
        doc.dirty = false;
        self.with_editor(|ed, _| ed.install(doc));
    }

    /// The document's file moved or was named.
    pub fn moved(&self) {
        // A data file's name is the root of its breadcrumb.
        if let Some(init) = self.data() {
            self.with_data(|ed| ed.set_look(init.shell.look()));
            return;
        }
        let Some(init) = self.init() else { return };
        let path = init.shell.document.path();
        self.with_editor(|ed, _| {
            ed.doc().path = path;
            ed.refresh();
        });
    }

    /// The display choices changed.
    pub fn settings_changed(&self) {
        use dioxus_native::winit::window::Theme;
        let theme = match app::settings().appearance {
            flower_doc_editor::Appearance::System => None,
            flower_doc_editor::Appearance::Light => Some(Theme::Light),
            flower_doc_editor::Appearance::Dark => Some(Theme::Dark),
        };
        self.window.set_theme(theme);
        self.with_editor(|ed, shell| ed.set_look(shell.look()));
        // The toolbar's menus tick the choices.
        if let Some(init) = self.init() {
            init.shell.stale.set(true);
            init.pages.update();
        }
        app::poll(self.window.id());
    }

    /// The window's close button, or File ▸ Close: a document's window
    /// goes once its platform document agrees (on the Mac it has been asked
    /// already; elsewhere it asks if changes would be lost), Settings'
    /// at once.
    pub fn close_requested(&self) {
        flower_doc_editor::trace(|| format!("close requested {:?}", self.window.id()));
        match self.document() {
            Some(document) => document.ask_to_close(self),
            None => app::post(AppEvent::Close(self.window.id())),
        }
    }

    /// The window has gone: so does its document.
    pub fn closed(&self) {
        if self.init().is_some() {
            platform::spelling::closed(self.window.id());
        }
        if let Some(document) = self.document() {
            document.close();
        }
    }

    /// A command from a menu or the toolbar, for this window.
    pub fn command(&self, c: Command) {
        if self.data().is_some() {
            self.data_command(c);
            return;
        }
        // The frontmatter is shown in the document's place: a command for
        // the document's text has nothing to act on, and a chord is a key
        // for the frontmatter's editor.
        if let Some(front) = self.front() {
            match c {
                Command::Frontmatter
                | Command::Save
                | Command::SaveAs
                | Command::Close
                | Command::ExportPdf
                | Command::EditTemplate => {}
                Command::Reflow | Command::PageView => self.hide_front(),
                Command::Chord(k, code, m) => {
                    self.in_scope(|| front.key(k, code, as_command(m)));
                    return;
                }
                ref c if c.is_app() => {}
                _ => return,
            }
        }
        match c {
            Command::Frontmatter => self.toggle_front(),
            Command::Link => crate::context::prompt_link(self),
            Command::TemplateDetails => self.open_panel(Panel::Details),
            #[cfg(not(target_arch = "wasm32"))]
            Command::BrowseTemplates => self.open_panel(Panel::Universe),
            #[cfg(not(target_arch = "wasm32"))]
            Command::NewTemplate => crate::templates::prompt_new(self),
            #[cfg(not(target_arch = "wasm32"))]
            Command::EditTemplate => crate::templates::edit(),
            Command::InsertImage => crate::insert::image(self),
            Command::ExportPdf => platform::print::export(self),
            Command::PageView => {
                if let Some(p) = self.pages() {
                    p.show(Mode::Pages);
                }
            }
            Command::Reflow => {
                if let Some(p) = self.pages() {
                    p.show(Mode::Reflow);
                }
            }
            Command::Save => {
                if let Some(d) = self.document() {
                    d.save();
                }
            }
            Command::SaveAs => {
                if let Some(d) = self.document() {
                    d.save_as();
                }
            }
            Command::Close => self.close_requested(),
            Command::CheckDocument => platform::spelling::check_document(self),
            Command::Replace(loc, len, word, with) => {
                platform::spelling::replace(self, loc, len, &word, &with)
            }
            Command::IgnoreSpelling(w) => platform::spelling::ignore(self, &w),
            Command::LearnSpelling(w) => platform::spelling::learn(self, &w),
            Command::LookUp(loc, len) => platform::lookup::show(self, loc, len),
            c if c.is_app() => app::run_app(c),
            c => {
                self.with_editor(|ed, shell| match c {
                    Command::Chord(k, code, m) => shell.key(ed, k, code, m),
                    Command::Table(t) => ed.table(t),
                    Command::Highlight(colour) => edit(ed, |d| d.highlight(colour)),
                    Command::OpenLink => {
                        ed.open_link();
                    }
                    Command::CopyLink => ed.copy_link(),
                    Command::FollowFootnote => {
                        ed.follow_footnote();
                    }
                    Command::InsertFootnote => edit(ed, Doc::insert_footnote),
                    Command::InsertRule => edit(ed, Doc::insert_thematic_break),
                    Command::InsertPageBreak => edit(ed, Doc::insert_page_break),
                    Command::Verse => edit(ed, Doc::toggle_verse),
                    Command::PreserveBreaks => edit(ed, |d| {
                        let flow = match d.line_flow() {
                            LineFlow::Preserve => LineFlow::Fold,
                            _ => LineFlow::Preserve,
                        };
                        d.set_line_flow(flow);
                    }),
                    Command::Zoom(z) => shell.zoom(ed, z),
                    _ => {}
                });
            }
        }
    }
}

impl Page {
    /// A command for a data file's window: the file's own (Save, Save As,
    /// Close), the app's, the zoom, and a chord replayed as a key — Undo and
    /// Redo among them. The rest are a document's, and do nothing here.
    fn data_command(&self, c: Command) {
        match c {
            Command::Save => {
                if let Some(d) = self.document() {
                    d.save();
                }
            }
            Command::SaveAs => {
                if let Some(d) = self.document() {
                    d.save_as();
                }
            }
            Command::Close => self.close_requested(),
            Command::Zoom(z) => {
                if let Some(init) = self.data() {
                    let z = match z {
                        flower_doc_editor::ZoomCommand::In => flower_data_editor::ZoomCommand::In,
                        flower_doc_editor::ZoomCommand::Out => flower_data_editor::ZoomCommand::Out,
                        flower_doc_editor::ZoomCommand::Reset => {
                            flower_data_editor::ZoomCommand::Reset
                        }
                    };
                    self.with_data(|ed| init.shell.zoom(ed, z));
                }
            }
            Command::Chord(k, code, m) => {
                self.with_data(|ed| ed.key(k, code, as_command(m)));
            }
            c if c.is_app() => app::run_app(c),
            _ => {}
        }
    }
}

/// A chord's modifiers as the data editor reads them: its command key is ⌘
/// everywhere (flower-data-editor's `input.rs`), where off the Mac the
/// menus' is Ctrl.
fn as_command(m: dioxus::html::Modifiers) -> dioxus::html::Modifiers {
    use dioxus::html::Modifiers;
    if cfg!(any(target_vendor = "apple", target_arch = "wasm32")) || !m.contains(Modifiers::CONTROL)
    {
        return m;
    }
    (m - Modifiers::CONTROL) | Modifiers::META
}

/// A touchpad's scroll, followed for the throw its fingers leave as they
/// lift: their travel, and its recent times.
#[derive(Default)]
struct Touchpad {
    tracker: unit::scroll::Tracker,
    travelled: f64,
    /// Fingers came down, and have not lifted.
    down: bool,
    /// When the last event came, in milliseconds.
    last: f64,
}

/// The longest pause between a scroll's events, in milliseconds: one that
/// comes after a longer one begins a scroll of its own. Winit does not
/// promise a lift for every device (a mouse's, or a virtual pointer's,
/// smooth scroll never says its fingers lifted), and a scroll that never
/// ended would hold the view it began on for good.
const PAUSE: f64 = 150.0;

/// A finger that moves further than this, in CSS pixels, scrolls the pages:
/// short of it, it is a tap (the editor's own `SLOP`).
const FINGER_SLOP: f64 = 8.0;

/// The fingers on the page ([`Page::finger`]).
#[derive(Default)]
struct Fingers {
    /// Each finger down, and where it is, in CSS pixels.
    down: Vec<(FingerId, f64, f64)>,
    /// The one finger that came down on the pages.
    drag: Option<Drag>,
    /// Where that finger has been, for the speed it leaves the pages at.
    tracker: unit::scroll::Tracker,
    /// Two fingers on the pages: how far apart they were when last heard
    /// of, and the point between them.
    pinch: Option<(f64, (f64, f64))>,
}

/// A finger dragging the pages: where it came down, how far across it was
/// when last heard of, and whether it has gone far enough to scroll.
struct Drag {
    y: f64,
    last_x: f64,
    scrolling: bool,
}

/// What a finger's event asks of the pages.
#[derive(Debug, PartialEq)]
enum Fingered {
    /// Nothing: the finger is not the pages', and the editor hears it.
    Editors,
    /// Nothing, of a finger that is the pages'.
    Quiet,
    /// One came down on the pages, which it holds where they are.
    Hold,
    /// It has moved this far down from where it came down, and this far
    /// across since it was last heard of.
    Pull(f64, f64),
    /// It lifted: from a drag, leaving the pages at this speed (CSS pixels a
    /// millisecond down the document); from a tap, at none.
    Lift(Option<f64>),
    /// A second came down beside it: a pinch.
    Pinch,
    /// The two moved: their gap grew by `delta` of itself, about `at`,
    /// which itself moved `by`.
    Spread {
        delta: f64,
        at: (f64, f64),
        by: (f64, f64),
    },
    /// The last of a pinch's fingers lifted.
    Release,
}

impl Fingers {
    /// A finger `id` at `at`: down (`Some(true)`), up (`Some(false)`) or
    /// moved. `primary` for the first of a touch, `under` when it is over
    /// the pages, at `now` milliseconds.
    fn hear(
        &mut self,
        id: FingerId,
        at: (f64, f64),
        pressed: Option<bool>,
        primary: bool,
        under: bool,
        now: f64,
    ) -> Fingered {
        let ours = |f: &Self| f.drag.is_some() || f.pinch.is_some();
        match pressed {
            Some(true) => {
                // A first finger starts afresh, whatever a touch the system
                // took away left behind.
                if primary {
                    *self = Self::default();
                }
                self.down.retain(|d| d.0 != id);
                self.down.push((id, at.0, at.1));
                match self.down.len() {
                    1 if under => {
                        self.drag = Some(Drag {
                            y: at.1,
                            last_x: at.0,
                            scrolling: false,
                        });
                        self.tracker.reset();
                        self.tracker.push(now, at.1);
                        Fingered::Hold
                    }
                    2 if ours(self) && under => {
                        self.drag = None;
                        self.pinch = span(&self.down);
                        Fingered::Pinch
                    }
                    _ if ours(self) => Fingered::Quiet,
                    _ => Fingered::Editors,
                }
            }
            Some(false) => {
                self.down.retain(|d| d.0 != id);
                if self.pinch.is_some() {
                    // A pinch is over when either finger lifts, and the
                    // other does nothing more.
                    if self.down.is_empty() {
                        self.pinch = None;
                        return Fingered::Release;
                    }
                    return Fingered::Quiet;
                }
                let Some(drag) = self.drag.take() else {
                    return Fingered::Editors;
                };
                self.tracker.push(now, at.1);
                Fingered::Lift(drag.scrolling.then(|| -self.tracker.velocity(now)))
            }
            None => {
                if let Some(d) = self.down.iter_mut().find(|d| d.0 == id) {
                    (d.1, d.2) = at;
                }
                if let Some((was, (wx, wy))) = self.pinch {
                    let Some((gap, mid)) = span(&self.down) else {
                        return Fingered::Quiet;
                    };
                    self.pinch = Some((gap, mid));
                    return Fingered::Spread {
                        delta: if was > 1.0 { gap / was - 1.0 } else { 0.0 },
                        at: mid,
                        by: (mid.0 - wx, mid.1 - wy),
                    };
                }
                let Some(drag) = self.drag.as_mut() else {
                    return Fingered::Editors;
                };
                let (dx, dy) = (at.0 - drag.last_x, at.1 - drag.y);
                drag.last_x = at.0;
                if !drag.scrolling && dy.abs() > FINGER_SLOP {
                    drag.scrolling = true;
                }
                self.tracker.push(now, at.1);
                if drag.scrolling {
                    Fingered::Pull(dy, dx)
                } else {
                    Fingered::Quiet
                }
            }
        }
    }
}

/// How far apart two fingers are, and the point between them.
fn span(down: &[(FingerId, f64, f64)]) -> Option<(f64, (f64, f64))> {
    let [(_, ax, ay), (_, bx, by)] = down else {
        return None;
    };
    Some(((ax - bx).hypot(ay - by), ((ax + bx) / 2.0, (ay + by) / 2.0)))
}

/// The view a touchpad's fingers hold, and its offset when they came down.
#[derive(Clone, Copy, Debug)]
struct Held {
    pages: bool,
    from: f64,
}

/// What a wheel event asks of the views.
#[derive(Debug, PartialEq)]
enum Wheeled {
    /// A wheel's notch: stop a throw under way, and let Blitz scroll.
    Notch,
    /// Fingers came down to scroll, and have moved this far (positive
    /// toward the top) since.
    Begin(f64),
    /// They have moved this far since they came down.
    Pull(f64),
    /// They lifted: throw the view at this many CSS pixels a millisecond,
    /// down the offset, which may be none, to spring back to an end.
    Throw(f64),
    /// A scroll whose fingers were never seen to come down (X11's): Blitz's.
    Ignored,
}

impl Touchpad {
    /// A wheel event at `now` (milliseconds): a touchpad's `dy` in CSS
    /// pixels (positive toward the top, as Blitz has it), or a notch's
    /// (`None`), in its scroll's `phase`.
    fn wheel(&mut self, now: f64, dy: Option<f64>, phase: TouchPhase) -> Wheeled {
        let Some(dy) = dy else { return Wheeled::Notch };
        let paused = now - self.last > PAUSE;
        self.last = now;
        let phase = match phase {
            TouchPhase::Moved if paused => TouchPhase::Started,
            phase => phase,
        };
        match phase {
            TouchPhase::Started => {
                self.tracker.reset();
                self.travelled = dy;
                self.tracker.push(now, dy);
                self.down = true;
                Wheeled::Begin(self.travelled)
            }
            TouchPhase::Moved if self.down => {
                self.travelled += dy;
                self.tracker.push(now, self.travelled);
                Wheeled::Pull(self.travelled)
            }
            TouchPhase::Ended | TouchPhase::Cancelled if self.down => {
                self.down = false;
                // A positive delta moves toward the top: the offset falls.
                let vel = -self.tracker.velocity(now);
                Wheeled::Throw(if vel.abs() < 0.05 { 0.0 } else { vel })
            }
            _ => Wheeled::Ignored,
        }
    }
}

/// An edit no key stands for, then a repaint.
fn edit(ed: &Editor, f: impl FnOnce(&mut Doc)) {
    f(&mut ed.doc());
    ed.refresh();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fingers moving up the pad at a steady 1 px/ms (the page going down)
    /// pull the view as far as they go and throw it on as they lift;
    /// fingers that rested before they lifted throw nothing; a notch is the
    /// wheel's, and a scroll whose fingers were never seen to come down is
    /// Blitz's.
    #[test]
    fn a_finger_on_the_pages_drags_and_throws_them_and_two_pinch() {
        let (a, b) = (FingerId::from_raw(1), FingerId::from_raw(2));
        let mut f = Fingers::default();
        // Off the pages, a finger is the editor's, down, moved and up.
        assert_eq!(
            f.hear(a, (10.0, 10.0), Some(true), true, false, 0.0),
            Fingered::Editors
        );
        assert_eq!(
            f.hear(a, (10.0, 60.0), None, false, false, 8.0),
            Fingered::Editors
        );
        assert_eq!(
            f.hear(a, (10.0, 60.0), Some(false), false, false, 16.0),
            Fingered::Editors
        );
        // On them, one that stays put is a tap: it holds them and lets go.
        assert_eq!(
            f.hear(a, (100.0, 300.0), Some(true), true, true, 100.0),
            Fingered::Hold
        );
        assert_eq!(
            f.hear(a, (101.0, 304.0), None, false, true, 108.0),
            Fingered::Quiet
        );
        assert_eq!(
            f.hear(a, (101.0, 304.0), Some(false), false, true, 116.0),
            Fingered::Lift(None)
        );
        // One that moves pulls them, by how far it is from where it came
        // down, and leaves them moving the way it went: a finger going up
        // the window carries the document down it.
        assert_eq!(
            f.hear(a, (100.0, 300.0), Some(true), true, true, 200.0),
            Fingered::Hold
        );
        for i in 1..=10 {
            assert_eq!(
                f.hear(
                    a,
                    (100.0, 300.0 - i as f64 * 10.0),
                    None,
                    false,
                    true,
                    200.0 + i as f64 * 8.0
                ),
                Fingered::Pull(-(i as f64) * 10.0, 0.0)
            );
        }
        match f.hear(a, (100.0, 200.0), Some(false), false, true, 281.0) {
            Fingered::Lift(Some(vel)) => assert!(vel > 0.5, "{vel}"),
            other => panic!("{other:?}"),
        }
        // A second finger beside the first pinches: the gap doubles about
        // the point between them, which has not moved.
        assert_eq!(
            f.hear(a, (100.0, 300.0), Some(true), true, true, 400.0),
            Fingered::Hold
        );
        assert_eq!(
            f.hear(b, (200.0, 300.0), Some(true), false, true, 410.0),
            Fingered::Pinch
        );
        assert_eq!(
            f.hear(a, (50.0, 300.0), None, false, true, 420.0),
            Fingered::Spread {
                delta: 0.5,
                at: (125.0, 300.0),
                by: (-25.0, 0.0)
            }
        );
        // Either lifting ends it, and the one left drags nothing.
        assert_eq!(
            f.hear(b, (200.0, 300.0), Some(false), false, true, 430.0),
            Fingered::Quiet
        );
        assert_eq!(
            f.hear(a, (50.0, 400.0), None, false, true, 440.0),
            Fingered::Quiet
        );
        assert_eq!(
            f.hear(a, (50.0, 400.0), Some(false), false, true, 450.0),
            Fingered::Release
        );
    }

    #[test]
    fn a_touchpad_pulls_the_view_and_throws_it() {
        let mut t = Touchpad::default();
        assert_eq!(
            t.wheel(0.0, Some(-8.0), TouchPhase::Moved),
            Wheeled::Ignored
        );
        assert_eq!(
            t.wheel(0.0, Some(-8.0), TouchPhase::Started),
            Wheeled::Begin(-8.0)
        );
        for i in 1..=10 {
            let pulled = t.wheel(i as f64 * 8.0, Some(-8.0), TouchPhase::Moved);
            assert_eq!(pulled, Wheeled::Pull(-8.0 * (i + 1) as f64));
        }
        match t.wheel(84.0, Some(0.0), TouchPhase::Ended) {
            Wheeled::Throw(v) => assert!((v - 1.0).abs() < 0.05, "{v}"),
            w => panic!("no throw: {w:?}"),
        }
        assert_eq!(
            t.wheel(90.0, Some(-8.0), TouchPhase::Moved),
            Wheeled::Ignored
        );

        t.wheel(200.0, Some(-8.0), TouchPhase::Started);
        t.wheel(208.0, Some(-8.0), TouchPhase::Moved);
        assert_eq!(
            t.wheel(400.0, Some(0.0), TouchPhase::Ended),
            Wheeled::Throw(0.0)
        );

        assert_eq!(t.wheel(500.0, None, TouchPhase::Moved), Wheeled::Notch);
    }

    /// A smooth scroll whose fingers are never seen to lift (a mouse's, a
    /// virtual pointer's) begins again after a pause, so it holds the view
    /// under the pointer now, not the one it first began on.
    #[test]
    fn a_scroll_that_never_lifts_begins_again_after_a_pause() {
        let mut t = Touchpad::default();
        assert_eq!(
            t.wheel(1000.0, Some(-8.0), TouchPhase::Started),
            Wheeled::Begin(-8.0)
        );
        assert_eq!(
            t.wheel(1008.0, Some(-8.0), TouchPhase::Moved),
            Wheeled::Pull(-16.0)
        );
        assert_eq!(
            t.wheel(2000.0, Some(-8.0), TouchPhase::Moved),
            Wheeled::Begin(-8.0)
        );
    }
}
