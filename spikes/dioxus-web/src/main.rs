//! The Reflow and Pages views in the DOM, by dioxus-web: the least host that
//! can type in them. See README.md.

#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(target_arch = "wasm32")]
mod field;
#[cfg(target_arch = "wasm32")]
mod window;

fn main() {}
