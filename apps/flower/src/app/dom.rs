//! The app's windows in a browser's page (the `dom` feature): each a tree
//! dioxus-web keeps under an element of its own, drawn by the browser.
//!
//! There is no event loop to own: the browser has one. A turn is a task on
//! it, asked for by [`wake`] as winit's is by its proxy, and taken once
//! whatever asked has returned, so nothing is borrowed. What the browser
//! hears reaches the pages as winit's events (`platform/web/events.rs`),
//! and what the page's own elements hear, dioxus-web gives their handlers.
//!
//! dioxus-web means to run one app for as long as the page is open, and
//! has no way to end one. Its `run` is a future, though, and all the tree
//! has is in it: so it is kept here, polled by a task that can be told it
//! has gone, and dropped with its window ([`Tree`]).

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Waker as TaskWaker};

use dioxus::prelude::*;
use dioxus_native::winit::dpi::PhysicalSize;
use dioxus_native::winit::event::WindowEvent;
use dioxus_native::winit::keyboard::ModifiersState;
use dioxus_native::winit::window::{Theme, Window, WindowAttributes, WindowId};
use dioxus_vdom::{ScopeId, VirtualDom};

use super::{Answer, Windows, page, settle};
use crate::platform::{self, window::DomWindow};

/// A window: what stands for winit's, the element its page is under, and
/// the tree there.
struct Frame {
    window: Arc<DomWindow>,
    root: web_sys::Element,
    tree: Tree,
}

thread_local! {
    static FRAMES: RefCell<BTreeMap<WindowId, Frame>> = const { RefCell::new(BTreeMap::new()) };
    static NEXT: Cell<usize> = const { Cell::new(1) };
    /// Whether a turn is asked for already.
    static ASKED: Cell<bool> = const { Cell::new(false) };
}

/// Ask for a turn, for what was queued.
pub fn wake() {
    if ASKED.replace(true) {
        return;
    }
    wasm_bindgen_futures::spawn_local(async {
        ASKED.set(false);
        super::drain(&mut Tab);
        settle();
        platform::settled();
    });
}

/// What an editor call changed is drawn by dioxus-web, which the change
/// woke; the turn asked for here is the chrome's, to follow it.
pub fn poll(_id: WindowId) {
    wake();
}

/// What carries a parked closure its answer: there is one thread.
pub struct Waker;

impl Waker {
    pub fn new() -> Self {
        Self
    }

    pub fn answer(&self, answer: Answer) {
        super::on_turn(move || super::answered(&answer));
    }
}

/// Start the app, whose first turn opens its document.
pub fn run() {
    crate::guard::install_hook();
    platform::start();
    platform::launched();
    wake();
}

/// The element window `id`'s page is under.
pub fn root(id: WindowId) -> Option<web_sys::Element> {
    FRAMES.with_borrow(|f| f.get(&id).map(|f| f.root.clone()))
}

/// Tell every page `event`, as winit would its window.
fn tell(event: impl Fn(&DomWindow) -> Option<WindowEvent>) {
    let windows: Vec<_> = FRAMES.with_borrow(|f| f.values().map(|f| f.window.clone()).collect());
    for window in windows {
        if let (Some(event), Some(page)) = (event(&window), page(window.id())) {
            page.window_event(&event, ModifiersState::default());
            page.after_event(&event);
        }
    }
}

/// The browser's window has another size.
pub fn resized() {
    let (w, h) = platform::inner_size();
    tell(|window| {
        window.resize(w, h);
        Some(WindowEvent::SurfaceResized(PhysicalSize::new(w, h)))
    });
}

/// The system went dark, or light: the windows no choice of the reader's
/// holds to one follow it.
pub fn recoloured(dark: bool) {
    tell(|window| {
        let was = window.theme();
        window.set_system(if dark { Theme::Dark } else { Theme::Light });
        let now = window.theme();
        (now != was)
            .then_some(now)
            .flatten()
            .map(WindowEvent::ThemeChanged)
    });
}

/// The windows of a tab, which are this module's own.
struct Tab;

impl Windows for Tab {
    fn make(
        &mut self,
        app: fn() -> Element,
        contexts: Vec<Box<dyn Any>>,
        _attributes: WindowAttributes,
    ) -> (Arc<dyn Window>, Rc<dioxus_vdom::Runtime>) {
        let id = WindowId::from_raw(NEXT.replace(NEXT.get() + 1));
        let (w, h) = platform::inner_size();
        let window = Arc::new(DomWindow::new(id, w, h, platform::system_dark()));
        let root = platform::add_root();
        let mut vdom = VirtualDom::new(app);
        for c in contexts {
            vdom.insert_any_root_context(c);
        }
        let shared: Arc<dyn Window> = window.clone();
        let held = shared.clone();
        vdom.in_scope(ScopeId::ROOT, move || {
            let head: Rc<dyn dioxus_document::Document> = Rc::new(crate::head::Head { window: id });
            provide_context(held);
            provide_context(head);
        });
        let runtime = vdom.runtime();
        let config = dioxus_web::Config::new().rootelement(root.clone());
        let tree = Tree::grow(async move {
            dioxus_web::run(vdom, config).await;
        });
        FRAMES.with_borrow_mut(|f| f.insert(id, Frame { window, root, tree }));
        (shared, runtime)
    }

    fn remove(&mut self, id: WindowId) {
        // Out of the map first: what the tree drops may ask after a window.
        if let Some(frame) = FRAMES.with_borrow_mut(|f| f.remove(&id)) {
            frame.tree.fell();
            frame.root.remove();
        }
    }

    /// With the window's page rather than in the document's `<head>`, so
    /// that it goes when the window does.
    fn head(
        &mut self,
        id: WindowId,
        name: &str,
        attributes: &[(String, String)],
        contents: Option<String>,
    ) {
        // The tab's title is the document's (`platform/web/document.rs`).
        if name == "title" {
            return;
        }
        let Some(root) = root(id) else { return };
        let Some(element) = root
            .owner_document()
            .and_then(|d| d.create_element(name).ok())
        else {
            return;
        };
        for (name, value) in attributes {
            let _ = element.set_attribute(name, value);
        }
        if let Some(contents) = contents {
            element.set_text_content(Some(&contents));
        }
        let _ = root.append_child(&element);
    }

    /// A tab is closed by its browser.
    fn quit(&mut self) {}
}

/// A future that runs until it is dropped from outside.
struct Tree(Rc<RefCell<Growing>>);

#[derive(Default)]
struct Growing {
    /// `None` once the window has gone.
    future: Option<Pin<Box<dyn Future<Output = ()>>>>,
    /// The task that polls it.
    task: Option<TaskWaker>,
}

impl Tree {
    /// Run `future`: as far as it goes now, which for dioxus-web is the
    /// page built and in the document, and the rest as it is woken.
    fn grow(future: impl Future<Output = ()> + 'static) -> Self {
        let mut future: Pin<Box<dyn Future<Output = ()>>> = Box::pin(future);
        let done = future
            .as_mut()
            .poll(&mut Context::from_waker(TaskWaker::noop()))
            .is_ready();
        let growing = Rc::new(RefCell::new(Growing {
            future: (!done).then_some(future),
            task: None,
        }));
        let tree = growing.clone();
        wasm_bindgen_futures::spawn_local(std::future::poll_fn(move |cx| {
            let mut g = growing.borrow_mut();
            g.task = Some(cx.waker().clone());
            match g.future.as_mut() {
                Some(f) => f.as_mut().poll(cx),
                None => Poll::Ready(()),
            }
        }));
        Self(tree)
    }

    /// Drop it, and let its task end.
    fn fell(self) {
        let (future, task) = {
            let mut g = self.0.borrow_mut();
            (g.future.take(), g.task.take())
        };
        drop(future);
        if let Some(task) = task {
            task.wake();
        }
    }
}
