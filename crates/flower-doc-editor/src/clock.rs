//! Time, in a window or in a browser tab.
//!
//! On `wasm32-unknown-unknown`, `std::time::Instant::now` panics — there is no
//! clock under std there — and tokio's timers need tokio's runtime, which
//! dioxus-native starts only off the web. So the editor reads the time and
//! waits through here: `web_time`'s `Instant`, which is std's own off the web
//! and `performance.now()` on it, and a sleep that is tokio's off the web and
//! the page's `setTimeout` on it.

use std::sync::Arc;
use std::time::Duration;

use blitz_traits::shell::{ShellProvider, next_frame};
use dioxus::prelude::try_consume_context;

pub use web_time::{Instant, SystemTime, UNIX_EPOCH};

/// Milliseconds since the first time this was asked: the times a finger's
/// throw is read from (`unit::scroll::Tracker`).
pub fn ms() -> f64 {
    thread_local! {
        static START: Instant = Instant::now();
    }
    START.with(|start| start.elapsed().as_secs_f64() * 1000.0)
}

/// Wait for the window's next frame, in a task of the page's: what the task
/// changes then is drawn in that frame. A page moved by a timer instead is
/// off the display's beat, and goes further in some frames than in others.
/// Where the window has no frames to tell of, a wait of 8 ms.
pub async fn frame() {
    // The shell is let go of before the wait: it holds its window.
    let next = try_consume_context::<Arc<dyn ShellProvider>>().map(|shell| next_frame(&*shell));
    let framed = match next {
        Some(next) => next.await,
        None => false,
    };
    if !framed {
        sleep(Duration::from_millis(8)).await;
    }
}

/// Wait `d`, without holding up the thread.
#[cfg(not(target_arch = "wasm32"))]
pub async fn sleep(d: Duration) {
    tokio::time::sleep(d).await;
}

/// Wait `d`, without holding up the thread.
#[cfg(target_arch = "wasm32")]
pub async fn sleep(d: Duration) {
    let ms = d.as_millis().min(i32::MAX as u128) as i32;
    let wake = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(wake).await;
}
