//! flower-doc-editor — an **embeddable** editor widget for Dioxus's native backend
//! (`dioxus-native` 0.8.0-alpha.4, Blitz): an HTML/CSS renderer on wgpu, with
//! no webview and no browser engine.
//!
//! A host makes an [`Editor`] with [`use_editor`] in its component, puts
//! [`Editor::render`] in its page, and hands the editor the window's events
//! it reads ([`Editor::key`] through [`pressed`], and
//! [`Editor::window_event`]). What the editor cannot do by itself it asks of
//! the host's [`Host`]: the clipboard, opening a link, the context menu, and
//! the [`Request`]s — Save, Save As, the zoom, the settings — that a host
//! answers in its own way. It draws with the [`Look`] the host gives it, and
//! [`Editor::set_look`] changes it. `apps/flower` is one such host: its
//! menu bar, file dialogs, settings file and settings panel are all outside
//! this crate.
//!
//! Where to look:
//!
//! - [`editor`]: the state, and the repaint that turns the document into
//!   rows — over the bridge's `Frame`, so a keystroke renders one row and
//!   memoizes the rest — and only the rows in view ([`viewport`]).
//! - [`dispatch`]: where keys and the input method arrive; [`input`] maps
//!   keys to commands.
//! - [`motion`]: caret geometry, visual-line motion, the pointer.
//! - [`text`]: proportional rows, wrapped and hit-tested by parley; [`row`]
//!   draws them; [`source`] builds the source view's.
//! - [`blocks`]: what is drawn in place of rows — tables ([`table`]),
//!   media ([`media`]), and formulas and diagrams ([`picture`]). **Adding a kind of block is that file.**
//! - [`link`]: ⌘-click on a link or footnote, and what a context menu offers.
//! - [`find`] / [`findbar`], [`host`], [`ime`], [`status`].
//! - [`view`]: the stylesheet — light and dark — and the page.
//!
//! `FLOWER_TRACE=1` logs keys, pointer events and repaint timings to stderr;
//! `FLOWER_OUTLINE=1` outlines every visual line and run.
//!
//! Underneath the markup is [`bridge`]: the glyph→run coalescing, the class
//! mapping and the frame delta, which name no Dioxus type.
//!
//! What a host should know, most of it from Blitz rather than from the editor:
//!
//! - **The window's keys are the host's to hand over.** Keys come from
//!   winit, not DOM focus (`keys.rs` says why), so the host decides which key
//!   is the editor's. The editor fills the window, or the box the host gives
//!   it ([`Editor::set_bounds`]); the page's stylesheet still clips at
//!   `body`, so a host covers what lies outside the box ([`Bounds`]).
//! - **One editor in a window is live.** A page slid over another is two
//!   editors drawn at once, and the keys, the input method and assistive
//!   tech's [`TEXT_ID`] are the live one's alone: a host with two says which
//!   ([`Editor::set_live`], [`Host::live`]). Everything an editor draws is
//!   placed in the box the host puts it in, never in the window, so it moves
//!   with a box that is moved; what it is told ([`Bounds`]) and what it
//!   tells of the window's coordinates are of the box at rest.
//! - **Patch winit on macOS.** Press-and-hold accents, the emoji picker and
//!   dictation need the patched `winit-appkit` in diaryx-org's Blitz
//!   fork (`patches/winit-appkit`); a `[patch]` here would not reach a host's
//!   build.

mod access;
mod blocks;
mod bridge;
pub mod clock;
mod dispatch;
mod editor;
mod find;
mod findbar;
mod host;
mod ime;
mod input;
mod keys;
mod link;
mod live;
mod media;
mod motion;
mod picture;
mod row;
mod source;
mod status;
#[cfg(any(test, target_arch = "wasm32"))]
mod svg_size;
mod table;
mod text;
mod touch;
mod trace;
mod view;
mod viewport;

pub use access::{TEXT_ID, is_text_run};
pub use blocks::{Directive, locate as locate_media};
pub use bridge::rows::code as ink_code;
pub use editor::{Bounds, Editor, Look, STATUS, Status, use_editor, use_shared_editor};
pub use host::{Around, Clipboard, Host, InputArea, Lines, Picture, Request};
pub use input::{TableCommand, ZoomCommand};
pub use keys::pressed;
pub use link::{Context, Footnote};
pub use media::{picture_size, resolve as media_path};
pub use picture::{FormulaFile, MAX_DIAGRAM, Svg, diagram_file, formula_file, pictures_coming};
pub use row::{PAD, Pointer, PressMode, Target, press_mode};
pub use text::{Blob, Faces, Grid, Type, find_fonts_ahead};
pub use trace::trace;
pub use view::{Appearance, Palette, stylesheet, themed};
