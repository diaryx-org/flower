//! Code highlighted, as a module of its own ([`flower_plugin`](../../crates/flower-plugin)).

#[cfg(target_arch = "wasm32")]
flower_plugin::export!(flower_highlight::Highlight);
