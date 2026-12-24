//! The bridge from flower's rows to Dioxus's nodes: glyphs coalesced into runs
//! ([`rows`]), a run's style as CSS classes ([`style`]), and the frame delta
//! that lets a keystroke render one row and reuse the rest ([`frame`]).
//!
//! None of it names a Dioxus type. The virtual-DOM spike
//! (`spikes/dioxus-widget`) keeps a copy of its own for its measurements.

pub mod frame;
pub mod rows;
pub mod style;
