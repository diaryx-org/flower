//! The Reflow and Pages views in the DOM, by dioxus-web: the least host that
//! can type in them. See README.md.

#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(target_arch = "wasm32")]
mod field;
#[cfg(target_arch = "wasm32")]
mod window;

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
#[path = "../../../apps/flower-web/src/fonts.rs"]
mod fonts;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::io::Result<()> {
    let dir = std::env::args_os().nth(1);
    fonts::write(
        dir.expect("usage: flower-dom <folder for the fonts>")
            .as_ref(),
    )
}
