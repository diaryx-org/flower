//! The page, and what the editor and the pages ask of their host.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use dioxus::html::{Code, Key, Modifiers};
use dioxus::prelude::*;
use dioxus_native::winit::dpi::PhysicalSize;
use dioxus_native::winit::event::WindowEvent;
use dioxus_native::winit::window::Window;
use dioxus_vdom::{Runtime, ScopeId};
use flower_doc::{Doc, Format};
use flower_doc_editor::{
    Bounds, Clipboard, Editor, Faces, Host, InputArea, Look, Pointer, Type, use_editor,
};
use flower_pages::fonts::{Served, Shelf};
use flower_pages::{Area, Choices, Mode, Pages, PagesPane, Template};
use wasm_bindgen::prelude::*;

use crate::field::Field;
use crate::window::DomWindow;

/// The toolbar's height, in CSS pixels.
const BAR: f64 = 40.0;

/// The editor's faces after the body's: Typst's own files, so one that a
/// document has asked for is in the browser's cache.
const FACES: [&str; 5] = [
    "LibertinusSerif-Italic.otf",
    "LibertinusSerif-Bold.otf",
    "LibertinusSerif-BoldItalic.otf",
    "DejaVuSansMono.ttf",
    "DejaVuSansMono-Bold.ttf",
];

pub struct App {
    pub ed: Editor,
    pub pages: Rc<Pages>,
    window: Arc<DomWindow>,
    runtime: Rc<Runtime>,
    scope: ScopeId,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
    pub static FIELD: Rc<Field> = Field::new();
    /// The faces the editor measures the Source view with: the body's, and
    /// the rest of [`FACES`] once that view is first shown.
    static FONTS: RefCell<Faces> = RefCell::default();
    static SOURCE: RefCell<String> = const { RefCell::new(String::new()) };
    /// What waits for a setting to be done ([`Desk::park`]).
    static PARKED: RefCell<Vec<(u64, Box<dyn FnOnce()>)>> = const { RefCell::new(Vec::new()) };
    static TOKEN: Cell<u64> = const { Cell::new(0) };
}

pub fn app() -> Option<Rc<App>> {
    APP.with(|a| a.borrow().clone())
}

impl App {
    pub fn run<R>(&self, f: impl FnOnce() -> R) -> R {
        self.runtime.in_scope(self.scope, f)
    }

    /// A key to the editor, and the pages brought up to date: whether the
    /// editor took it.
    pub fn key(&self, key: Key, code: Code, mods: Modifiers) -> bool {
        let taken = self.run(|| self.ed.key_taken(key, code, mods));
        self.sync();
        taken
    }

    pub fn event(&self, event: &WindowEvent) {
        self.run(|| self.ed.window_event(event));
        self.sync();
    }

    /// Bring the pages up to date with the document.
    pub fn sync(&self) {
        let source = self.ed.doc().view == flower_doc::View::Source;
        self.pages.follow(source);
        self.pages.update();
    }

    /// Place the editor and the pages in the window.
    fn place(&self) {
        let pane = self.pages.place();
        let (w, h) = self.size();
        self.run(|| {
            self.ed.set_bounds(Some(Bounds {
                left: 0.0,
                top: BAR,
                width: w - pane,
                height: h - BAR,
            }))
        });
        self.pages.update();
    }

    fn size(&self) -> (f64, f64) {
        let s = self.window.surface_size();
        (s.width as f64, s.height as f64)
    }
}

/// The pages' host.
struct Desk;

impl flower_pages::Host for Desk {
    fn editor(&self) -> Option<Editor> {
        Some(app()?.ed.clone())
    }

    fn in_scope(&self, f: &mut dyn FnMut()) {
        if let Some(app) = app() {
            app.run(f);
        }
    }

    fn area(&self) -> Area {
        let Some((width, height)) = app().map(|a| a.size()) else {
            return Area::default();
        };
        Area {
            top: BAR,
            width,
            height: height - BAR,
            column: Some(720.0),
            ..Area::default()
        }
    }

    fn dark(&self) -> bool {
        dark()
    }

    fn choices(&self) -> Choices {
        Choices {
            template: Template::default(),
            size: 16.0,
            zoom: 1.0,
            paper: (612.0, 792.0),
            paper_size: None,
        }
    }

    /// The setting runs on this thread, so its answer is called here; what
    /// waits for it runs on a turn of its own, when nothing is borrowed.
    fn park(&self, then: Box<dyn FnOnce()>) -> Box<dyn FnOnce() + Send> {
        let token = TOKEN.replace(TOKEN.get() + 1);
        PARKED.with(|p| p.borrow_mut().push((token, then)));
        Box::new(move || {
            wasm_bindgen_futures::spawn_local(async move {
                let then = PARKED.with(|p| {
                    let mut p = p.borrow_mut();
                    let i = p.iter().position(|(t, _)| *t == token)?;
                    Some(p.swap_remove(i).1)
                });
                if let Some(then) = then {
                    then();
                }
            });
        })
    }

    /// The DOM draws itself.
    fn redraw(&self) {}

    fn switched(&self) {
        if let Some(app) = app() {
            app.place();
        }
    }

    /// On a turn of its own, as the app has it: the view is read while the
    /// event is handled.
    fn point(&self, p: Pointer) {
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(app) = app() {
                app.run(|| {
                    app.ed.pointer(p);
                    app.ed.ime_area();
                });
                app.sync();
            }
        });
    }
}

/// The editor's host.
struct Page;

impl Host for Page {
    fn covers(&self) -> bool {
        true
    }

    fn write_clipboard(&self, text: &str, html: Option<&str>) -> Result<(), String> {
        FIELD.with(|f| {
            *f.board.borrow_mut() = Clipboard {
                text: Some(text.into()),
                html: html.map(Into::into),
            }
        });
        Ok(())
    }

    fn read_clipboard(&self) -> Clipboard {
        FIELD.with(|f| f.board.borrow().clone())
    }

    fn input_area(&self, area: &InputArea) {
        FIELD.with(|f| f.place(area));
    }

    fn caret_area(&self, _ed: &Editor) -> Option<(f64, f64, f64)> {
        app()?.pages.caret_area()
    }
}

fn dark() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten())
        .is_some_and(|m| m.matches())
}

/// The browser window's size, in CSS pixels.
fn inner() -> (u32, u32) {
    let w = web_sys::window().expect("a window");
    let px = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(800.0) as u32;
    (px(w.inner_width()), px(w.inner_height()))
}

fn look() -> Look {
    let faces = FONTS.with_borrow(Faces::clone);
    Look {
        ty: Type {
            body: "\"Libertinus Serif\", \"DejaVu Sans Mono\", serif".into(),
            // Named last, the body's face: a row set in no face it has is
            // laid out as no lines, and drawn empty.
            mono: "\"DejaVu Sans Mono\", \"Libertinus Serif\", monospace".into(),
            faces,
            ..Type::default()
        },
        ..Look::default()
    }
}

#[component]
fn Root() -> Element {
    let window = use_hook(|| {
        let (w, h) = inner();
        Arc::new(DomWindow::new(w, h, dark()))
    });
    use_context_provider({
        let window = window.clone();
        move || window as Arc<dyn Window>
    });
    let ed = use_editor(
        || {
            let source = SOURCE.with(|s| s.borrow().clone());
            Doc::from_source(source, Format::Markdown).expect("a document")
        },
        look,
        || Rc::new(Page),
    );
    let pages = use_hook(|| Rc::new(Pages::new(Rc::new(Desk))));
    let mut mode = use_signal(|| Mode::Reflow);
    use_hook(|| {
        let app = App {
            ed: ed.clone(),
            pages: pages.clone(),
            window: window.clone(),
            runtime: Runtime::current(),
            scope: dioxus::core::current_scope_id(),
        };
        APP.with(|a| *a.borrow_mut() = Some(Rc::new(app)));
    });
    // The pane's signal is there once it is drawn: place the pages then.
    use_effect(|| {
        wasm_bindgen_futures::spawn_local(async {
            if let Some(app) = app() {
                app.place();
            }
            FIELD.with(|f| f.listen());
        });
    });
    let mut faces = use_signal(|| false);
    let show = move |m: Mode| {
        mode.set(m);
        wasm_bindgen_futures::spawn_local(async move {
            let fetched = m == Mode::Source && !faces() && fetch_faces().await;
            if let Some(app) = app() {
                if fetched {
                    faces.set(true);
                    app.run(|| app.ed.set_look(look()));
                }
                app.pages.show(m);
                app.sync();
            }
        });
    };
    let edit = |f: fn(&mut Doc)| {
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(app) = app() {
                app.run(|| {
                    f(&mut app.ed.doc());
                    app.ed.refresh();
                    app.ed.ime_area();
                });
                app.sync();
            }
        });
    };
    let on = move |m: Mode| if mode() == m { "true" } else { "false" };
    rsx! {
        {ed.render()}
        style { {flower_pages::CSS} }
        PagesPane { pages: pages.clone() }
        div { class: "bar", role: "toolbar", aria_label: "Formatting",
            // A press keeps the keys where they are.
            onmousedown: |e| e.prevent_default(),
            button { "aria-pressed": on(Mode::Reflow), onclick: move |_| show.clone()(Mode::Reflow), "Reflow" }
            button { "aria-pressed": on(Mode::Pages), onclick: move |_| show.clone()(Mode::Pages), "Pages" }
            button { "aria-pressed": on(Mode::Source), onclick: move |_| show.clone()(Mode::Source), "Source" }
            span { class: "gap" }
            button { aria_label: "Bold", onclick: move |_| edit(|d| d.toggle(flower_doc::InlineKind::Strong)), b { "B" } }
            button { aria_label: "Italic", onclick: move |_| edit(|d| d.toggle(flower_doc::InlineKind::Emph)), i { "I" } }
            button { onclick: move |_| edit(|d| { d.toggle_heading(2); }), "H2" }
            button { onclick: move |_| edit(|d| { d.undo(); }), "Undo" }
        }
    }
}

/// Fetch the editor's faces: whether they all came.
async fn fetch_faces() -> bool {
    let Some(served) = flower_pages::fonts::served() else {
        return false;
    };
    let mut files: Vec<Vec<u8>> =
        FONTS.with_borrow(|f| f.blobs().iter().map(|b| b.as_ref().to_vec()).collect());
    for file in FACES {
        let Some(data) = served.fetch(file).await else {
            return false;
        };
        files.push(data);
    }
    FONTS.set(files.into_iter().collect());
    true
}

/// Start the app: the body's face and its file's name, the catalogue of
/// every font, the URL their files are under, and the document.
#[wasm_bindgen]
pub fn start(name: &str, body: Vec<u8>, catalog: &str, at: String, source: String) {
    console_error_panic_hook::set_once();
    let shelf = Shelf::new(catalog).expect("the fonts' catalogue");
    shelf.give(name, body.clone());
    FONTS.set([body].into_iter().collect());
    SOURCE.with(|s| *s.borrow_mut() = source);
    let _ = flower_pages::set_up(flower_pages::Setup {
        served: Some(Served { shelf, at }),
        ..Default::default()
    });
    let resize = Closure::<dyn FnMut()>::new(|| {
        let Some(app) = app() else { return };
        let (w, h) = inner();
        app.window.resize(w, h);
        app.event(&WindowEvent::SurfaceResized(PhysicalSize::new(w, h)));
        app.place();
    });
    let _ = web_sys::window()
        .expect("a window")
        .add_event_listener_with_callback("resize", resize.as_ref().unchecked_ref());
    resize.forget();
    dioxus_web::launch::launch_cfg(Root, dioxus_web::Config::new());
}

/// The document's source, for a test to read.
#[wasm_bindgen]
pub fn source() -> String {
    app().map(|a| a.ed.doc().source.clone()).unwrap_or_default()
}

/// The selection, or the caret twice, in bytes of the source.
#[wasm_bindgen]
pub fn selection() -> Vec<usize> {
    app()
        .map(|a| {
            let d = a.ed.doc();
            let (s, e) = d.selection().unwrap_or((d.caret, d.caret));
            vec![s, e]
        })
        .unwrap_or_default()
}
