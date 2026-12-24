//! What UIKit alone knows: the scene's delegate, the screen's safe area,
//! what the keyboard covers, and that the app is being left.
//!
//! The Blitz fork draws a page over the whole screen, so the page keeps
//! clear of the rest itself: the toolbar's band runs up behind the status
//! bar as it does behind a Mac's title bar ([`title_bar`]), and the page
//! ends above the home indicator, or the keyboard where it is up
//! ([`covered`]).

use std::cell::Cell;
use std::ptr::NonNull;

use block2::RcBlock;
use dioxus_native::winit::window::Window;
use objc2::runtime::{AnyClass, AnyObject, AnyProtocol, NSObject};
use objc2::{ClassType, define_class, msg_send};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSNotification, NSNotificationCenter, NSString};

use crate::app;

define_class!(
    /// The scene's delegate, which `ios/Info.plist` names: iOS 27 ends an
    /// app without one as it launches. It has nothing to do, since winit
    /// hears the app by its notifications.
    // SAFETY: NSObject asks nothing of a subclass, and this has no Drop.
    #[unsafe(super(NSObject))]
    #[name = "FlowerSceneDelegate"]
    struct SceneDelegate;
);

/// Make the scene delegate's class known, before UIKit looks for it.
pub fn register() {
    let class: &AnyClass = SceneDelegate::class();
    if let Some(p) = AnyProtocol::get(c"UIWindowSceneDelegate") {
        // SAFETY: both are the runtime's own, and every method the protocol
        // has is optional.
        unsafe {
            objc2::ffi::class_addProtocol(std::ptr::from_ref(class).cast_mut(), p);
        }
    }
}

thread_local! {
    /// The safe area's top and bottom, in points.
    static SAFE: Cell<(f64, f64)> = const { Cell::new((0.0, 0.0)) };
    /// The screen's height, in points, as last measured.
    static HEIGHT: Cell<f64> = const { Cell::new(0.0) };
    /// The keyboard's top edge, in points from the top of the screen;
    /// infinity while it is down.
    static KEYBOARD: Cell<f64> = const { Cell::new(f64::INFINITY) };
}

/// How far a document window's page runs up behind the status bar.
pub fn title_bar() -> f64 {
    SAFE.get().0
}

/// How much of the page's foot the keyboard covers, or the home indicator.
pub fn covered() -> f64 {
    (HEIGHT.get() - KEYBOARD.get()).max(SAFE.get().1)
}

/// Read `window`'s safe area and height; whether either has changed, and
/// the page is to be laid out again. winit says so by a redraw alone.
pub fn measure(window: &dyn Window) -> bool {
    let (safe, scale) = (window.safe_area(), window.scale_factor());
    let now = (safe.top as f64 / scale, safe.bottom as f64 / scale);
    let height = window.surface_size().height as f64 / scale;
    let was = SAFE.replace(now);
    HEIGHT.replace(height) != height || was != now
}

/// Call `f` on each notification called `name`, for the life of the app.
/// UIKit's names are strings whose value is their own name.
fn on(name: &str, f: impl Fn(&NSNotification) + 'static) {
    // SAFETY: the centre calls with a notification it holds.
    let block = RcBlock::new(move |n: NonNull<NSNotification>| f(unsafe { n.as_ref() }));
    // SAFETY: with no queue the block runs on the thread that posts, which
    // for UIKit's is the main one, where it was made.
    let token = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(&NSString::from_str(name)),
            None,
            None,
            &block,
        )
    };
    std::mem::forget(token);
}

/// Hear the keyboard move, and the app being left.
pub fn observe() {
    let key = NSString::from_str("UIKeyboardFrameEndUserInfoKey");
    on("UIKeyboardWillChangeFrameNotification", move |n| {
        let Some(frame) = n.userInfo().and_then(|i| i.objectForKey(&key)) else {
            return;
        };
        let frame: &AnyObject = &frame;
        // SAFETY: the key's value is an NSValue of a rect.
        let rect: CGRect = unsafe { msg_send![frame, CGRectValue] };
        if KEYBOARD.replace(rect.origin.y) != rect.origin.y {
            app::on_turn(|| {
                for page in app::pages() {
                    page.place();
                    app::poll(page.window.id());
                }
            });
        }
    });
    // Before the app is in the background, where it may never have another
    // turn.
    on("UIApplicationWillResignActiveNotification", |_| {
        app::on_turn(super::keep_all);
    });
}
