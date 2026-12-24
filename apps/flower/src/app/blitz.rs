//! The event loop's handler: what dioxus-native's `launch` does for one
//! window, done here for every window the app has open.
//!
//! `launch` builds one `VirtualDom`, one Blitz document and one winit window
//! before the loop starts, and has no way to make another after. A document
//! app makes a window whenever the system opens a document — at launch,
//! from the Open panel, from Finder — so this owns blitz-shell's
//! [`BlitzApplication`] itself and assembles each window's page as `launch`
//! would ([`Windows::make`]), on the handler's turn, where an
//! `ActiveEventLoop` is to hand.
//!
//! Each window's events go to its page before Blitz sees them, as
//! `use_window_event` handlers do under `launch`: the keys to the overlay
//! and the editor, the rest to the editor and then Blitz.

use std::any::Any;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use blitz_dom::DocumentConfig;
use blitz_shell::{BlitzApplication, BlitzShellEvent, BlitzShellProxy, View, WindowConfig};
use dioxus::prelude::*;
use dioxus_native::DioxusDocument;
use dioxus_native::winit::application::ApplicationHandler;
use dioxus_native::winit::data_transfer::TypeHint;
use dioxus_native::winit::event::{StartCause, WindowEvent};
use dioxus_native::winit::event_loop::{
    ActiveEventLoop, AsyncRequestSerial, ControlFlow, DndAction, EventLoop, EventLoopProxy,
    EventLoopProxyProvider,
};
use dioxus_native::winit::keyboard::ModifiersState;
use dioxus_native::winit::window::{Window, WindowAttributes, WindowId};
use dioxus_vdom::{ScopeId, VirtualDom};

#[cfg(all(any(debug_assertions, feature = "drive"), not(target_arch = "wasm32")))]
use super::pages;
use super::{Answer, FOCUSED, Windows, answered, page, settle};
use crate::guard::guard;
use crate::platform;
use crate::renderer::Renderer;

thread_local! {
    static PROXY: OnceCell<BlitzShellProxy> = const { OnceCell::new() };
}

/// Wake the loop, for what was queued.
pub fn wake() {
    proxy().send_event(BlitzShellEvent::embedder_event(()));
}

/// What carries another thread's answer to the loop.
pub struct Waker(BlitzShellProxy);

impl Waker {
    pub fn new() -> Self {
        Self(proxy())
    }

    pub fn answer(&self, answer: Answer) {
        self.0.send_event(BlitzShellEvent::embedder_event(answer));
    }
}

/// Ask Blitz to poll `id`'s page: what an editor call changed is drawn.
pub fn poll(id: WindowId) {
    proxy().send_event(BlitzShellEvent::Poll { window_id: id });
}

/// A window's network provider: blitz-net's, with the pages' `data:` URLs
/// loaded in order (`flower_pages::net`); and blitz-net's own under it, which
/// the window's root context holds.
#[cfg(not(target_arch = "wasm32"))]
pub fn net(
    waker: Arc<dyn blitz_traits::net::NetWaker>,
) -> (Arc<flower_pages::net::Ordered>, Arc<blitz_net::Provider>) {
    let inner = Arc::new(blitz_net::Provider::new(Some(Arc::clone(&waker))));
    let net = flower_pages::net::Ordered::new(inner.clone(), waker);
    (net, inner)
}

/// The loop's proxy — or, with no loop (a test laying out a PDF), one that
/// wakes nothing, with a tokio runtime entered for Blitz's network provider.
pub fn proxy() -> BlitzShellProxy {
    PROXY.with(|p| {
        p.get_or_init(|| {
            #[derive(Debug)]
            struct Nowhere;
            impl EventLoopProxyProvider for Nowhere {
                fn wake_up(&self) {}
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                    .expect("a tokio runtime");
                std::mem::forget(rt.enter());
                std::mem::forget(rt);
            }
            BlitzShellProxy::new(EventLoopProxy::new(Arc::new(Nowhere))).0
        })
        .clone()
    })
}

/// Start the app: the platform's pieces first, then the loop, which runs
/// until the app quits.
pub fn run() {
    crate::guard::install_hook();
    let mut builder = EventLoop::builder();
    platform::event_loop(&mut builder);
    let event_loop = builder.build().expect("an event loop");
    event_loop.set_control_flow(ControlFlow::Wait);
    let (proxy, queue) = BlitzShellProxy::new(event_loop.create_proxy());
    PROXY.with(|p| p.set(proxy.clone()).ok());

    // Blitz's network provider reads pictures on tokio, and the editor's
    // word count waits on its timer; entered for the life of the app.
    // A browser tab has neither: its fetches and its timers are the page.s.
    #[cfg(not(target_arch = "wasm32"))]
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a tokio runtime");
    #[cfg(not(target_arch = "wasm32"))]
    let _guard = rt.enter();

    #[cfg(all(any(debug_assertions, feature = "drive"), not(target_arch = "wasm32")))]
    crate::drive::start({
        let p = proxy.clone();
        move || p.send_event(BlitzShellEvent::embedder_event(()))
    });
    platform::start();
    let app = App {
        blitz: BlitzApplication::new(proxy, queue),
        ready: false,
        mods: HashMap::new(),
        frames: HashMap::new(),
        drops: HashMap::new(),
    };
    event_loop.run_app(app).expect("the event loop");
}

struct App {
    blitz: BlitzApplication<Renderer>,
    /// Whether the loop can make windows yet (`can_create_surfaces`).
    ready: bool,
    /// The modifiers held, per window, for the keys.
    mods: HashMap<WindowId, ModifiersState>,
    /// What each window has painted, for [`redraw`].
    frames: HashMap<WindowId, Frame>,
    /// Files dropped on a window, asked for and on their way.
    drops: HashMap<AsyncRequestSerial, WindowId>,
}

/// What a window has painted, for [`redraw`].
#[derive(Default)]
struct Frame {
    /// The viewport it last painted at — its drawable size, in physical
    /// pixels, and its scale — if it has painted at all.
    viewport: Option<((u32, u32), f32)>,
    /// Whether its page has changed since.
    changed: bool,
}

/// The windows, on a turn of the loop's.
struct Turn<'a> {
    app: &'a mut App,
    event_loop: &'a dyn ActiveEventLoop,
}

impl Windows for Turn<'_> {
    /// Make a window: a `VirtualDom` on `root` with `contexts`, its Blitz
    /// document, and the winit window it draws in — what `launch` and
    /// dioxus-native's `can_create_surfaces` do, for any number of windows.
    /// The page is given the window and the renderer as `launch` gives
    /// them; not `launch`'s window-event handlers, since the page's events
    /// come from here.
    fn make(
        &mut self,
        root: fn() -> Element,
        contexts: Vec<Box<dyn Any>>,
        attributes: WindowAttributes,
    ) -> (Arc<dyn Window>, Rc<dioxus_vdom::Runtime>) {
        let attributes = platform::identified(attributes);
        let proxy = self.app.blitz.proxy.clone();
        let mut vdom = VirtualDom::new(root);
        for c in contexts {
            vdom.insert_any_root_context(c);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let config = {
            let (net, fetches) = net(Arc::new(proxy.clone()));
            vdom.provide_root_context(fetches);
            DocumentConfig {
                net_provider: Some(net as _),
                ..Default::default()
            }
        };
        // A tab's fetches are the browser's, and its faces the page's own:
        // a browser shows Blitz no system font.
        #[cfg(target_arch = "wasm32")]
        let config = DocumentConfig {
            net_provider: Some(platform::net(&proxy)),
            font_ctx: Some(platform::font_context()),
            ..Default::default()
        };
        let document = DioxusDocument::new(vdom, config);
        let runtime = document.vdom.runtime();
        let renderer = Renderer::new();
        let config =
            WindowConfig::with_attributes(Box::new(document), renderer.clone(), attributes);
        let mut view = View::init(config, self.event_loop, &proxy);
        let window = view.window.clone();
        {
            let doc = view.downcast_doc_mut::<DioxusDocument>();
            let w = window.clone();
            let head: Rc<dyn dioxus_document::Document> = Rc::new(crate::head::Head {
                window: window.id(),
            });
            doc.vdom.in_scope(ScopeId::ROOT, move || {
                provide_context(w);
                provide_context(renderer);
                provide_context(head);
            });
            doc.initial_build();
        }
        #[cfg(not(target_arch = "wasm32"))]
        crate::access::install(&mut view, window.id());
        view.resume();
        view.request_redraw();
        self.app.blitz.windows.insert(window.id(), view);
        (window, runtime)
    }

    fn remove(&mut self, id: WindowId) {
        self.app.mods.remove(&id);
        self.app.frames.remove(&id);
        if let Some(view) = self.app.blitz.windows.remove(&id) {
            drop(view);
        }
    }

    fn head(
        &mut self,
        id: WindowId,
        name: &str,
        attributes: &[(String, String)],
        contents: Option<String>,
    ) {
        if let Some(view) = self.app.blitz.windows.get_mut(&id) {
            view.downcast_doc_mut::<DioxusDocument>()
                .create_head_element(name, attributes, &contents);
            poll(id);
        }
    }

    fn quit(&mut self) {
        self.event_loop.exit();
    }
}

impl App {
    /// Take what the platform asked for since the last turn.
    fn drain(&mut self, event_loop: &dyn ActiveEventLoop) {
        if self.ready {
            super::drain(&mut Turn {
                app: self,
                event_loop,
            });
        }
    }

    /// `FLOWER_DRIVE`'s gestures, to the document window in front.
    #[cfg(all(any(debug_assertions, feature = "drive"), not(target_arch = "wasm32")))]
    fn drive(&mut self, event_loop: &dyn ActiveEventLoop) {
        let target = crate::drive::TARGET.lock().unwrap().clone();
        let named = target.and_then(|t| pages().into_iter().find(|p| p.window.title() == t));
        let Some(p) = named
            .or_else(|| platform::main_page().and_then(page))
            .or_else(|| pages().into_iter().find(|p| !p.is_settings()))
        else {
            return;
        };
        let id = p.window.id();
        for event in crate::drive::take(p.window.scale_factor()) {
            self.window_event(event_loop, id, event);
        }
    }
}

/// Redraw a window — covered or not, when what it shows has changed.
///
/// Blitz paints only a window it believes visible, and believes what
/// `Occluded` last said, or, before that, the window's visibility when it
/// was made. A document window is made hidden and shown once it is placed,
/// and AppKit reports occlusion only as a change: a window shown already
/// covered — opened while another app is in front, or restored to another
/// Space — goes from unseen to unseen, and nothing is reported. Left to that,
/// it would paint nothing, not its page and not at the frame its document
/// restored, and stay blank until it was uncovered: in Mission Control, in
/// the window switcher, in a capture. (wgpu refuses those frames too; the
/// wgpu-hal of the Blitz fork, its `patches/wgpu-hal`, draws them.)
///
/// So a window Blitz thinks unseen still paints a frame that shows
/// something new — a new size or scale, or its page changed — and is left
/// out only of the frames that change nothing but an animation: a blinking
/// caret would otherwise keep a window no one sees drawing.
fn redraw(event_loop: &dyn ActiveEventLoop, view: &mut View<Renderer>, frame: &mut Frame) {
    let (now, blocked) = {
        let inner = view.doc.inner();
        let viewport = inner.viewport();
        (
            (viewport.window_size, viewport.scale()),
            inner.has_pending_critical_resources(),
        )
    };
    //
    // Not on an iPhone, where unseen is in the background, and iOS refuses
    // the GPU to an app there.
    let owed = !cfg!(target_os = "ios")
        && !view.is_visible
        && (frame.changed || frame.viewport != Some(now));
    if owed {
        view.is_visible = true;
    }
    let start = flower_doc_editor::clock::Instant::now();
    view.handle_winit_event(event_loop, WindowEvent::RedrawRequested);
    flower_doc_editor::trace(|| format!("redraw {:.1} ms", start.elapsed().as_secs_f64() * 1000.0));
    if owed {
        view.is_visible = false;
    }
    // The tree assistive tech reads, as the frame just drawn shows it: Blitz
    // rebuilds it on a poll that finds changes, which this app's own
    // resolves have often taken first. A no-op while no assistive tech is
    // listening.
    #[cfg(not(target_arch = "wasm32"))]
    view.build_accessibility_tree();
    // Blitz paints nothing while a stylesheet or font the page waits on is
    // still loading; its arrival asks for another redraw.
    if (view.is_visible || owed) && !blocked {
        *frame = Frame {
            viewport: Some(now),
            changed: false,
        };
    }
}

impl ApplicationHandler for App {
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.ready = true;
        self.blitz.can_create_surfaces(event_loop);
        platform::launched();
        self.drain(event_loop);
    }

    fn destroy_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.blitz.destroy_surfaces(event_loop);
    }

    fn new_events(&mut self, event_loop: &dyn ActiveEventLoop, cause: StartCause) {
        self.blitz.new_events(event_loop, cause);
    }

    fn window_event(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let page = page(window_id);
        match &event {
            // Never Blitz's, which would drop the window and quit with the
            // last: a document is asked first, and a document app outlives
            // its windows.
            WindowEvent::CloseRequested => {
                match page {
                    Some(p) => p.close_requested(),
                    None => super::close(
                        &mut Turn {
                            app: self,
                            event_loop,
                        },
                        window_id,
                    ),
                }
                return;
            }
            WindowEvent::Destroyed => return,
            // Files dragged over a document window are taken as a copy, and
            // read once they are dropped: a picture among them is put in at
            // the caret (`insert.rs`).
            WindowEvent::DragEntered { id, .. } | WindowEvent::DragPosition { id, .. }
                if page.is_some() =>
            {
                let files = event_loop
                    .data_transfer(*id)
                    .is_ok_and(|t| t.has_type(&TypeHint::UriList));
                let actions: &[DndAction] = if files { &[DndAction::Copy] } else { &[] };
                let _ = event_loop.set_valid_dnd_actions(*id, actions);
            }
            WindowEvent::DragDropped { id, .. } if page.is_some() => {
                if let Ok(serial) = event_loop.fetch_data_transfer(*id, &TypeHint::UriList) {
                    self.drops.insert(serial, window_id);
                }
            }
            // A tab is told of a drop by the page (`platform/web`), which
            // has the files themselves and no paths to them.
            #[cfg(not(target_arch = "wasm32"))]
            WindowEvent::DataTransferReceived { serial, value, .. } => {
                if self.drops.get(serial) == Some(&window_id)
                    && let Ok(uris) = value.try_as_uris()
                {
                    // Files are dragged as `file://` URIs; any other is a
                    // link, and left out.
                    let paths = uris
                        .iter()
                        .filter_map(|u| url::Url::parse(u).ok()?.to_file_path().ok())
                        .collect();
                    self.drops.remove(serial);
                    if let Some(p) = &page {
                        guard(|| crate::insert::dropped(p, paths));
                    }
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.mods.insert(window_id, m.state());
            }
            WindowEvent::Focused(true) => {
                FOCUSED.set(Some(window_id));
                if let Some(p) = &page {
                    guard(|| p.focused());
                }
            }
            _ => {}
        }
        if let Some(p) = &page {
            let mods = self.mods.get(&window_id).copied().unwrap_or_default();
            if guard(|| p.window_event(&event, mods)).unwrap_or(true) {
                poll(window_id);
                settle();
                self.proxy_wake_up(event_loop);
                return;
            }
        }
        if let Some(view) = self.blitz.windows.get_mut(&window_id) {
            let frame = self.frames.entry(window_id).or_default();
            guard(|| {
                if matches!(event, WindowEvent::RedrawRequested) {
                    redraw(event_loop, view, frame);
                    return;
                }
                // A change a poll made to the page is laid out at the next
                // redraw, and a pointer event before it would hit-test the
                // tree as it was, through nodes the change removed — a
                // panic in Blitz's `hit_inner`. So the page is brought up to
                // date first: a no-op when nothing changed.
                if matches!(
                    event,
                    WindowEvent::PointerMoved { .. }
                        | WindowEvent::PointerButton { .. }
                        | WindowEvent::MouseWheel { .. }
                ) {
                    let time = view.current_animation_time();
                    view.doc.inner_mut().resolve(time);
                }
                view.handle_winit_event(event_loop, event.clone())
            });
        }
        if let Some(p) = &page {
            guard(|| p.after_event(&event));
        }
        poll(window_id);
        settle();
        // What other threads sent meanwhile, and the poll just asked for:
        // winit on Wayland wakes the loop for them only once input stops, so
        // pages set in a few milliseconds waited out a run of typing.
        self.proxy_wake_up(event_loop);
    }

    fn proxy_wake_up(&mut self, event_loop: &dyn ActiveEventLoop) {
        while let Ok(event) = self.blitz.event_queue.try_recv() {
            // A press assistive tech asks for is carried out as a click,
            // through this app's own handling of window events, so the page
            // and the editor see it as they see a hand's.
            // What it asks of the document's text is the editor's.
            #[cfg(not(target_arch = "wasm32"))]
            if let BlitzShellEvent::Accessibility { window_id, data } = &event
                && let accesskit_xplat::WindowEvent::ActionRequested(request) = &**data
            {
                let edited = self
                    .blitz
                    .windows
                    .get(window_id)
                    .is_some_and(|view| crate::access::action(view, *window_id, request));
                if edited {
                    continue;
                }
                let events = self
                    .blitz
                    .windows
                    .get(window_id)
                    .map(|view| view.accessibility_action_events(request))
                    .unwrap_or_default();
                for e in events {
                    self.window_event(event_loop, *window_id, e);
                }
                continue;
            }
            match event {
                BlitzShellEvent::Embedder(e) => {
                    if let Some(answer) = e.downcast_ref::<Answer>() {
                        guard(|| answered(answer));
                    }
                }
                // Blitz's own handling of these, noting which windows'
                // pages changed, for `redraw`.
                BlitzShellEvent::Poll { window_id } => {
                    let start = flower_doc_editor::clock::Instant::now();
                    if let Some(view) = self.blitz.windows.get_mut(&window_id)
                        && guard(|| view.poll()).unwrap_or(false)
                    {
                        self.frames.entry(window_id).or_default().changed = true;
                    }
                    flower_doc_editor::trace(|| {
                        format!("poll {:.1} ms", start.elapsed().as_secs_f64() * 1000.0)
                    });
                }
                BlitzShellEvent::RequestRedraw { doc_id } => {
                    for (id, view) in &self.blitz.windows {
                        if view.doc.id() == doc_id {
                            self.frames.entry(*id).or_default().changed = true;
                            view.request_redraw();
                        }
                    }
                }
                event => {
                    guard(|| self.blitz.handle_blitz_shell_event(event_loop, event));
                }
            }
        }
        self.drain(event_loop);
        #[cfg(all(any(debug_assertions, feature = "drive"), not(target_arch = "wasm32")))]
        self.drive(event_loop);
        settle();
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        // What other threads sent, whatever woke the loop (see the end of
        // `window_event`).
        self.proxy_wake_up(event_loop);
        self.blitz.about_to_wait(event_loop);
    }

    #[cfg(target_os = "macos")]
    fn macos_handler(
        &mut self,
    ) -> Option<&mut dyn dioxus_native::winit::platform::macos::ApplicationHandlerExtMacOS> {
        Some(self)
    }
}

#[cfg(target_os = "macos")]
impl dioxus_native::winit::platform::macos::ApplicationHandlerExtMacOS for App {
    fn standard_key_binding(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        window_id: WindowId,
        action: &str,
    ) {
        self.blitz
            .standard_key_binding(event_loop, window_id, action);
    }
}
