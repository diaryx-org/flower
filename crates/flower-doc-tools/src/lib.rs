//! The formatting tools of flower's document editor, for any Dioxus-native
//! host: what a phone and a desktop format a document with, drawn in unit's
//! glass.
//!
//! - [`FormatStrip`](fn@FormatStrip): the row over a phone's keyboard, and the
//!   panel its `Aa` puts in the keyboard's place.
//! - [`FormatBar`](fn@FormatBar): a desktop's bar of menus.
//! - [`seam`]: the two pieces that are the system's on iOS with the `swift`
//!   feature, that panel and the edit menu over a selection.
//!
//! Both drawings are of one view model (`tools.rs`). A tool changes the
//! document directly and tells the host ([`Hands::on_change`]), which has its
//! editor repaint; that keeps the keyboard where it is. What only the host can
//! do is its [`Hands`], and what only it can insert its [`Extra`]s.
//!
//! A host puts [`CSS`] in its page once, and draws:
//!
//! ```ignore
//! let doc = flower_doc_tools::SharedDoc(editor.shared_doc());
//! rsx! {
//!     style { {flower_doc_tools::CSS} }
//!     if keyboard > 0.0 {
//!         FormatStrip { doc, bottom: keyboard, hands, drawing }
//!     }
//! }
//! ```

mod bar;
pub mod seam;
mod strip;
mod tools;

pub use bar::FormatBar;
pub use strip::{FormatStrip, STRIP_H};
pub use tools::{Extra, Hands, SharedDoc};

/// The tools' own styles, on unit's.
pub const CSS: &str = r#"
.fbar { display: flex; align-items: center; gap: 2px; padding: 0 12px; }
.fbar .fcat { height: 24px; padding: 0 8px; gap: 4px; border-radius: 12px; font: 500 13px var(--unit-font);
              color: var(--unit-text); }
/* As wide as Style's widest name, Subhead, so the menus after it hold still
   as the caret moves. */
.fbar .fstyle { min-width: 84px; justify-content: space-between; }
.fstrip { position: absolute; left: 0; right: 0; z-index: 7; display: flex; flex-direction: column; }
/* The row and its menu are panes of unit's glass (`unit-glass`, in their
   markup), over the page. */
.fstrip .frow { height: 48px; margin: 4px 8px 8px; display: flex; align-items: center;
                justify-content: space-between; padding: 0 6px; box-sizing: border-box; }
.fstrip .fkey { min-width: 38px; height: 38px; border-radius: 12px; display: flex; align-items: center; justify-content: center;
                font-size: 18px; color: var(--unit-text); }
.fstrip .fkey.wide { min-width: 84px; font-size: 15px; }
.fstrip .fkey.b { font-weight: 700; }
.fstrip .fkey.i { font-style: italic; font-weight: 500; }
.fstrip .fkey:hover { background: var(--unit-control-hover); }
.fstrip .fkey.on { background: var(--unit-selection); color: var(--unit-accent); }
.fstrip .fmenu { display: flex; flex-wrap: wrap; gap: 6px; padding: 8px; margin: 0 8px; }
/* The panel: as tall as its groups, to a part of the screen, and scrolled
   past that. */
.fstrip .fpanel { margin: 0 8px; padding: 10px; max-height: 232px; overflow-y: auto; overscroll-behavior: contain;
                  display: flex; flex-direction: column; gap: 8px; box-sizing: border-box; }
.fstrip .fgroup { display: flex; flex-wrap: wrap; gap: 6px; }
.fstrip .fhead { font: 600 12px var(--unit-font); color: var(--unit-dim); padding: 2px 4px 0; }
.fstrip .fopt { padding: 7px 12px; border-radius: 16px; background: var(--unit-track); font-size: 15px; }
.fstrip .fopt:hover { background: var(--unit-control-hover); }
.fstrip .fopt.on { background: var(--unit-accent); color: #fff; }
"#;
