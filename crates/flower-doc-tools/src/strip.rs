//! The row over a phone's keyboard — `Aa`, Style ▾, Bold, Italic, List ▾,
//! Insert ▾, Link, and the key that puts the keyboard away — whose `Aa` swaps
//! the keyboard for a panel of every other tool and back. On a phone it is the
//! only way to format, there being no ⌘ keys, so a host shows it for as long
//! as the keyboard is up.
//!
//! The panel is the system's where the build has it (`swift`, on iOS): an
//! input view in the keyboard's place, at the keyboard's height, with Delete,
//! Space and Return on it (`swift/Panel.swift`, through the seam as
//! `formatpanel`). Anywhere else it is a pane of glass over the row.

use dioxus::prelude::*;

use crate::seam;
use crate::tools::{Hands, Menu, PANEL, SharedDoc, Tool, use_tools};

/// What the row over the keyboard takes from the page: a capsule 48 points
/// tall, 4 under the text above it and 8 over the keyboard, as Notes' row
/// floats on iOS 26.
pub const STRIP_H: f64 = 60.0;

/// The row over the keyboard, and the panel its `Aa` puts in the
/// keyboard's place.
///
/// `bottom` is how far its foot stands over its container's: the keyboard's
/// height in a page that fills the window, 0 in a `unit::Frame`'s `foot`.
/// `drawing` is any number that changes when the caret or the document has,
/// neither of which the document tells of.
#[component]
pub fn FormatStrip(doc: SharedDoc, bottom: f64, hands: Hands, drawing: u64) -> Element {
    let (props, send) = use_tools(doc, hands);
    // The system's panel, in the keyboard's place, where the build has one:
    // up while `props.panel`, and put away with the row.
    let native_panel = seam::use_surface(PANEL, seam::Place::Keyboard, &props, send);
    let opt = |label: &'static str, on: bool, e: Tool| {
        rsx! { unit::Pressable { inline: true, refuses_keys: true, key: "{label}", role: "menuitem", class: if on { "fopt on" } else { "fopt" }, onpress: move |_| send.call(e.clone()), "{label}" } }
    };
    let key = |label: &'static str, name: &'static str, class: &'static str, on: bool, e: Tool| {
        rsx! { unit::Pressable { inline: true, refuses_keys: true, "aria-label": name, "aria-pressed": if on { "true" } else { "false" }, class: if on { "{class} on" } else { "{class}" }, onpress: move |_| send.call(e.clone()), "{label}" } }
    };
    let glyph = |name: &'static str, d: &'static str, on: bool, e: Tool| {
        rsx! { unit::Pressable { inline: true, refuses_keys: true, "aria-label": name, "aria-pressed": on.then_some("true"), class: if on { "fkey on" } else { "fkey" }, onpress: move |_| send.call(e.clone()), unit::Icon { d, size: 20.0 } } }
    };
    let open = props.menu;
    let style = props.style;
    rsx! {
        div { class: "fstrip", style: "bottom: {bottom}px",
            // The press is the strip's: nothing under it takes the focus.
            onmousedown: move |e: MouseEvent| e.prevent_default(),
            if let Some(m) = open {
                div { role: "menu", class: "fmenu unit-glass",
                    match m {
                        Menu::Style => rsx! {
                            for (label, level) in [("Body", 0_u32), ("Title", 1), ("Heading", 2), ("Subhead", 3)] {
                                {opt(label, style == label, Tool::Style { level })}
                            }
                            {opt("Quote", props.quote, Tool::Quote)}
                            {opt("Code", props.code_block, Tool::Code)}
                        },
                        Menu::List => rsx! {
                            {opt("• Bullets", false, Tool::Bullets)}
                            {opt("1. Numbers", false, Tool::Numbers)}
                            {opt("☐ Checklist", props.task, Tool::Checklist)}
                            {opt("Indent", false, Tool::Indent)}
                            {opt("Outdent", false, Tool::Outdent)}
                        },
                        Menu::Insert => rsx! {
                            {opt("Paste", false, Tool::Paste)}
                            if props.photo { {opt("Photo", false, Tool::Photo)} }
                            for x in &props.extras {
                                {opt(x.label, false, Tool::Host { id: x.id.to_string() })}
                            }
                            {opt("Divider", false, Tool::Divider)}
                            {opt("Highlight", props.mark, Tool::Highlight)}
                            {opt("Strike", props.strike, Tool::Strike)}
                        },
                    }
                }
            }
            // The panel `Aa` raises over the row, where the keyboard's place
            // is not the app's to fill: every tool the row and its menus
            // have no room for, in groups, to be scrolled through.
            if props.panel && !native_panel {
                div { role: "menu", "aria-label": "Formatting Panel", class: "fpanel unit-glass",
                    div { class: "fgroup",
                        {opt("Undo", false, Tool::Undo)}
                        {opt("Redo", false, Tool::Redo)}
                    }
                    div { class: "fhead", "Text" }
                    div { class: "fgroup",
                        if props.can.underline { {opt("Underline", props.underline, Tool::Underline)} }
                        {opt("Strike", props.strike, Tool::Strike)}
                        {opt("Highlight", props.mark, Tool::Highlight)}
                        {opt("Code", props.code, Tool::InlineCode)}
                    }
                    div { class: "fhead", "Paragraph" }
                    div { class: "fgroup",
                        if props.can.blockquote { {opt("Quote", props.quote, Tool::Quote)} }
                        if props.can.code_block { {opt("Code Block", props.code_block, Tool::Code)} }
                        {opt("Verse", props.verse, Tool::Verse)}
                    }
                    if props.can.alignment {
                        div { class: "fgroup",
                            for (to, label) in [("left", "Left"), ("center", "Center"), ("right", "Right"), ("justify", "Justify")] {
                                {opt(label, props.align == to, Tool::Align { to: to.to_string() })}
                            }
                        }
                    }
                    if props.can.move_block {
                        div { class: "fgroup",
                            {opt("Move Up", false, Tool::MoveUp)}
                            {opt("Move Down", false, Tool::MoveDown)}
                        }
                    }
                    div { class: "fhead", "Insert" }
                    div { class: "fgroup",
                        if props.can.footnote { {opt("Footnote", false, Tool::Footnote)} }
                        if props.can.page_break { {opt("Page Break", false, Tool::PageBreak)} }
                        if props.can.table {
                            {opt("Table, 2 Columns", false, Tool::Table { cols: 2 })}
                            {opt("Table, 3 Columns", false, Tool::Table { cols: 3 })}
                            {opt("Table, 4 Columns", false, Tool::Table { cols: 4 })}
                        }
                    }
                    if props.table {
                        div { class: "fhead", "Table" }
                        div { class: "fgroup",
                            {opt("Row Above", false, Tool::TableRow { below: false })}
                            {opt("Row Below", false, Tool::TableRow { below: true })}
                            {opt("Column Left", false, Tool::TableColumn { right: false })}
                            {opt("Column Right", false, Tool::TableColumn { right: true })}
                            {opt("Delete Row", false, Tool::DeleteRow)}
                            {opt("Delete Column", false, Tool::DeleteColumn)}
                        }
                    }
                }
            }
            div { class: "frow unit-glass unit-glass-pill",
                {key("Aa", "Formatting Panel", "fkey", props.panel, Tool::Panel)}
                unit::Pressable { inline: true, refuses_keys: true, "aria-label": "{style}", "aria-expanded": if open == Some(Menu::Style) { "true" } else { "false" }, class: if open == Some(Menu::Style) { "fkey wide on" } else { "fkey wide" }, onpress: move |_| send.call(Tool::Open { menu: Menu::Style }), "{style} " unit::Icon { d: unit::icon::paths::CHEVRON_DOWN, size: 14.0 } }
                {key("B", "Bold", "fkey b", props.bold, Tool::Bold)}
                {key("I", "Italic", "fkey i", props.italic, Tool::Italic)}
                {glyph("Lists", unit::icon::paths::LIST, open == Some(Menu::List), Tool::Open { menu: Menu::List })}
                {glyph("Insert", unit::icon::paths::PLUS, open == Some(Menu::Insert), Tool::Open { menu: Menu::Insert })}
                {glyph("Link", unit::icon::paths::LINK, props.link, Tool::Link)}
                {glyph("Hide Keyboard", unit::icon::paths::KEYBOARD_DOWN, false, Tool::Lower)}
            }
        }
    }
}
