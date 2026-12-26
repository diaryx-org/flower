//! What UIKit alone knows of the app: its scene's delegate, and that it is
//! being left.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::runtime::{AnyClass, AnyProtocol, NSObject};
use objc2::{ClassType, define_class};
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

/// Hear the app being left.
pub fn observe() {
    // Before the app is in the background, where it may never have another
    // turn.
    on("UIApplicationWillResignActiveNotification", |_| {
        app::on_turn(super::keep_all);
    });
}
