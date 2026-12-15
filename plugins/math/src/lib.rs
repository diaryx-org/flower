//! TeX formulas to SVG, as a module of their own ([`flower_plugin`](../../crates/flower-plugin)).

#[cfg(target_arch = "wasm32")]
flower_plugin::export!(flower_math::Formula);
