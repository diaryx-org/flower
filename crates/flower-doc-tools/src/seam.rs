//! The seam between a component and a native drawing of it.
//!
//! A host's interface is Blitz's, in unit's glass. Two pieces are the system's,
//! on iOS: the edit menu over a selection (`UIEditMenuInteraction`, in
//! `swift/EditMenu.swift`), because only the system's own Paste reads the
//! pasteboard without iOS asking "Allow Paste"; and the formatting panel
//! `Aa` puts in the keyboard's place (`swift/Panel.swift`), because only an
//! input view stands where the keyboard stood. Everything else that was
//! once drawn in SwiftUI through here is drawn in Blitz.
//!
//! A component on the seam is a view model in Rust — `Props`, everything it
//! shows, and `Event`, everything a person can do to it — and a drawing of
//! those props. Every decision stays in Rust: the native view holds no state
//! Rust does not, and does nothing but send an event.
//!
//! [`use_surface`] is the whole of it for a component:
//!
//! ```ignore
//! let send = use_callback(move |e: EditMenuEvent| /* act on it */);
//! seam::use_surface("editmenu", Place::Menu, &menu, send);
//! ```
//!
//! On iOS with the `swift` feature, Rust mounts a surface through the
//! Objective-C class `FlowerSeam` by its kind's name, sends it the props as
//! JSON after every render they change in, and drops it — which takes it
//! off the screen — when the component goes. What is done to it comes back
//! as JSON through one block, to a channel per surface that a task of the
//! component's awaits: nothing is polled.
//!
//! A kind is drawn natively when this build has a native drawing of it
//! (`FlowerSeam.supports:`) and `FLOWER_BLITZ` does not name it — a
//! comma-separated list of kinds, or `all` — which leaves the page its
//! Blitz stand-in for the menu, and the row its pane of glass for the panel.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dioxus::prelude::*;
use dioxus_native::winit::window::Window;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

/// Where a surface goes.
#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Place {
    /// The system's edit menu (`UIEditMenuInteraction`), pointing at
    /// `props.rect`, for as long as it is mounted.
    Menu,
    /// In the keyboard's place, as the input view of the view the keyboard
    /// types into, while `props.panel`.
    Keyboard,
}

/// Whether `kind` is drawn natively in this build.
pub fn native(kind: &str) -> bool {
    thread_local! {
        static KNOWN: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
    }
    KNOWN.with(|k| {
        *k.borrow_mut()
            .entry(kind.to_string())
            .or_insert_with(|| imp::supports(kind) && !forced_blitz(kind))
    })
}

fn forced_blitz(kind: &str) -> bool {
    let list = std::env::var("FLOWER_BLITZ").unwrap_or_default();
    list.split(',')
        .map(str::trim)
        .any(|k| k == kind || k == "all")
}

/// Every mounted surface's channel, by the id Swift sends its events with.
static ROUTES: Mutex<BTreeMap<u64, UnboundedSender<String>>> = Mutex::new(BTreeMap::new());
static NEXT: AtomicU64 = AtomicU64::new(1);

/// An event from Swift, for the surface `id`.
#[cfg_attr(not(all(feature = "swift", target_os = "ios")), allow(dead_code))]
fn deliver(id: u64, event: String) {
    if let Some(tx) = ROUTES.lock().unwrap().get(&id) {
        let _ = tx.send(event);
    }
}

/// Draw this component natively if this build can: mount `kind` at `place`
/// with `props`, keep it showing the props of every render, and hand what
/// is done to it to `on_event`. Returns whether it is drawn natively, in
/// which case the component draws nothing itself.
///
/// Call it on every render, as any hook. A kind and a place are fixed for
/// the component's life; only the props change.
pub fn use_surface<P, E>(kind: &'static str, place: Place, props: &P, on_event: Callback<E>) -> bool
where
    P: Serialize,
    E: DeserializeOwned + 'static,
{
    let on = use_hook(|| native(kind));
    let id = use_hook(|| NEXT.fetch_add(1, Ordering::Relaxed));
    let surface = use_hook(|| Rc::new(RefCell::new(None::<imp::Surface>)));
    let sent = use_hook(|| Rc::new(RefCell::new(String::new())));
    let window = use_hook(try_consume_context::<Arc<dyn Window>>);

    if on {
        let json = serde_json::to_string(props).expect("props serialise");
        if *sent.borrow() != json {
            if let Some(s) = surface.borrow().as_ref() {
                s.update(&json);
            }
            *sent.borrow_mut() = json;
        }
    }

    use_hook({
        let (surface, sent, window) = (surface.clone(), sent.clone(), window.clone());
        move || {
            if !on {
                return;
            }
            let (tx, mut rx) = unbounded_channel();
            ROUTES.lock().unwrap().insert(id, tx);
            spawn(async move {
                // There is nothing to put a surface over until the window
                // is up.
                let place_json = serde_json::to_string(&place).unwrap();
                loop {
                    let mounted = imp::mount(kind, &place_json, &sent.borrow(), id);
                    if let Some(s) = mounted {
                        *surface.borrow_mut() = Some(s);
                        break;
                    }
                    unit_native::sleep(Duration::from_millis(100)).await;
                }
                while let Some(event) = rx.recv().await {
                    match serde_json::from_str::<E>(&event) {
                        Ok(e) => on_event.call(e),
                        Err(err) => eprintln!("seam: {kind} sent {event}: {err}"),
                    }
                    // Ask for the frame from inside the event loop's own
                    // handling of a wake-up. Blitz asks for it only in
                    // `about_to_wait` on iOS, and winit-uikit queues a redraw
                    // asked for there until the run loop next wakes — which,
                    // with nothing polling, is the next touch on the Blitz
                    // view. Once, after yielding, so that the change the
                    // event made has been rendered by then.
                    Yield(false).await;
                    if let Some(w) = window.as_ref() {
                        w.request_redraw();
                    }
                }
            });
        }
    });

    use_drop({
        let surface = surface.clone();
        move || {
            ROUTES.lock().unwrap().remove(&id);
            // Dropping it takes it off the screen.
            surface.borrow_mut().take();
        }
    });

    on
}

/// Pending once, waking itself: the rest of the task runs on the next poll.
struct Yield(bool);

impl std::future::Future for Yield {
    type Output = ();
    fn poll(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<()> {
        if self.0 {
            return std::task::Poll::Ready(());
        }
        self.0 = true;
        cx.waker().wake_by_ref();
        std::task::Poll::Pending
    }
}

#[cfg(all(feature = "swift", target_os = "ios"))]
mod imp {
    use std::sync::Once;

    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::NSString;

    unsafe extern "C" {
        /// Nothing, but naming it links `swift/`'s object — and with it the
        /// class `FlowerSeam` — out of the static library.
        fn flower_seam_link();
    }

    fn class() -> Option<&'static AnyClass> {
        unsafe { flower_seam_link() };
        AnyClass::get(c"FlowerSeam")
    }

    pub fn supports(kind: &str) -> bool {
        let Some(class) = class() else { return false };
        let kind = NSString::from_str(kind);
        unsafe { msg_send![class, supports: &*kind] }
    }

    pub struct Surface(Retained<AnyObject>);

    pub fn mount(kind: &str, place: &str, props: &str, id: u64) -> Option<Surface> {
        static SINK: Once = Once::new();
        let class = class()?;
        SINK.call_once(|| {
            let sink = RcBlock::new(|id: u64, event: *mut NSString| {
                if let Some(event) = unsafe { event.as_ref() } {
                    super::deliver(id, event.to_string());
                }
            });
            unsafe {
                let _: () = msg_send![class, setSink: &*sink];
            }
        });
        let (kind, place, props) = (
            NSString::from_str(kind),
            NSString::from_str(place),
            NSString::from_str(props),
        );
        let made: Option<Retained<AnyObject>> =
            unsafe { msg_send![class, mountKind: &*kind, place: &*place, props: &*props, id: id] };
        made.map(Surface)
    }

    impl Surface {
        pub fn update(&self, props: &str) {
            let props = NSString::from_str(props);
            unsafe {
                let _: () = msg_send![&*self.0, update: &*props];
            }
        }
    }

    impl Drop for Surface {
        fn drop(&mut self) {
            unsafe {
                let _: () = msg_send![&*self.0, unmount];
            }
        }
    }
}

#[cfg(not(all(feature = "swift", target_os = "ios")))]
mod imp {
    pub fn supports(_: &str) -> bool {
        false
    }

    pub enum Surface {}

    pub fn mount(_: &str, _: &str, _: &str, _: u64) -> Option<Surface> {
        None
    }

    impl Surface {
        pub fn update(&self, _: &str) {
            match *self {}
        }
    }
}
