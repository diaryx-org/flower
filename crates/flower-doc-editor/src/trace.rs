//! `FLOWER_TRACE=1`: what each key, pointer event, IME event and repaint did,
//! on stderr, each line stamped with the milliseconds since the first. The
//! editor's own instrument for the input path, which is where Blitz and a
//! browser differ most. In a browser, where there is neither, `trace` in the
//! page's address (`?trace`) asks for it, in the console.

use crate::clock::Instant;
use std::sync::OnceLock;

pub fn trace(line: impl FnOnce() -> String) {
    thread_local! {
        static ON: bool = asked();
    }
    static START: OnceLock<Instant> = OnceLock::new();
    if ON.with(|on| *on) {
        let at = START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0;
        say(&format!("{at:9.1} {}", line()));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn asked() -> bool {
    std::env::var_os("FLOWER_TRACE").is_some()
}

#[cfg(not(target_arch = "wasm32"))]
fn say(line: &str) {
    eprintln!("{line}");
}

#[cfg(target_arch = "wasm32")]
fn asked() -> bool {
    web_sys::window()
        .and_then(|w| w.location().search().ok())
        .is_some_and(|s| s.trim_start_matches('?').split('&').any(|p| p == "trace"))
}

#[cfg(target_arch = "wasm32")]
fn say(line: &str) {
    web_sys::console::log_1(&line.into());
}
