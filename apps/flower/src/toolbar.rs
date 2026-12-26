//! A document window's tools, in unit's toolbars: the formatting tools, then
//! the display controls.
//!
//! Style ▾ · **B** *I* U · Format ▾ · Lists ▾ · Insert ▾ · Undo Redo … Source · PDF · Pages · Reflow · Aa ▾
//!
//! All of them are one row along the window's top, and on a phone two
//! ([`Part`]): the file, its name, and what is done to the view along the
//! top, and the formatting along the foot, over the keyboard. How a row is
//! drawn, and that it runs up behind the system's title bar, is unit's.
//!
//! Each tool is a unit button, which assistive tech reads and presses, and
//! which leaves the keys with the editor when pressed. A tool that is a key
//! binding presses its chord; a tool with a ▾ opens
//! its menu from `menus.rs` in the page's overlay, ticked and enabled by the
//! same rules as the menu bar's.

use std::rc::Rc;

use dioxus::html::{Code, Key, Modifiers};
use dioxus::prelude::*;
use flower_doc::InlineKind;
use flower_doc_editor::Editor;
use unit::icon::paths;
use unit::{Button, MenuButton, ToggleButton, ToolGap, Toolbar};

use crate::app::{self, AppEvent};
use crate::commands::{CMD, Command, SHIFT};
use crate::menus::{self, Node};
use crate::page::{Chrome, DocInit};

/// What the tools' labels are drawn as; the rest of their look is unit's.
pub const CSS: &str = "
.tool-b { font-weight: 700; font-family: Georgia, serif; }
.tool-i { font-style: italic; font-family: Georgia, serif; }
.tool-u { text-decoration: underline; font-family: Georgia, serif; }
.tool-caret { font-size: 9px; padding-left: 4px; opacity: 0.7; }
.tool-name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
             text-align: center; font-weight: 600; }
/* Style ▾ holds the name of every style in one cell, the others hidden, so that
   it is as wide as the widest whichever the caret is in, and the tools after
   it never move as the caret does. */
.tool-styles { display: inline-grid; justify-items: start; }
.tool-styles > span { grid-area: 1 / 1; visibility: hidden; }
.tool-styles > .on { visibility: visible; }";

/// Which of the tools a row has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// All of them.
    Whole,
    /// A phone's top row: the file and the view.
    Top,
    /// A phone's foot: the text's own.
    Foot,
}

#[derive(Props, Clone)]
pub struct BarProps {
    ed: Editor,
    chrome: Chrome,
    part: Part,
}

impl PartialEq for BarProps {
    fn eq(&self, other: &Self) -> bool {
        self.chrome == other.chrome && self.part == other.part
    }
}

/// A row of tools.
#[allow(non_snake_case)]
pub fn Bar(props: BarProps) -> Element {
    let init = use_context::<DocInit>();
    let window = dioxus_native::use_window();
    let id = window.id();
    let c = &props.chrome;
    let shell = init.shell.clone();
    let ed = props.ed.clone();

    // A tool that presses a chord, and shows whether what it toggles is on.
    // `name` is what assistive tech reads.
    let chord = |label: &'static str,
                 name: &'static str,
                 class: &'static str,
                 on: bool,
                 enabled: bool,
                 ch: &'static str,
                 code: Code,
                 mods: Modifiers| {
        let (ed, shell) = (ed.clone(), shell.clone());
        rsx! {
            ToggleButton { class: "{class}", label: name, pressed: on, disabled: !enabled,
                refuses_keys: true,
                onchange: move |_| shell.key(&ed, Key::Character(ch.into()), code, mods),
                "{label}"
            }
        }
    };
    // A tool drawn as an icon, which presses a chord.
    let icon = |path: &'static str,
                name: &'static str,
                enabled: bool,
                ch: &'static str,
                code: Code,
                mods: Modifiers| {
        let (ed, shell) = (ed.clone(), shell.clone());
        rsx! {
            Button { class: "unit-icon", icon: path, label: name, disabled: !enabled, refuses_keys: true,
                onpress: move |_| shell.key(&ed, Key::Character(ch.into()), code, mods),
            }
        }
    };
    // A tool that opens one of `menus.rs`'s menus.
    let popup = |label: Element, name: &'static str, nodes: Vec<Node>| {
        let (entries, commands) = menus::entries(&nodes, Some(c), &app::app_state());
        let commands = Rc::new(commands);
        rsx! {
            MenuButton {
                label: name,
                refuses_keys: true,
                entries,
                onpick: move |i: usize| {
                    if let Some(cmd) = commands.get(i).cloned() {
                        app::post(AppEvent::Command(id, cmd));
                    }
                },
                {label}
                span { class: "tool-caret", "▾" }
            }
        }
    };
    let style = || popup(style_label(style_of(c)), "Style", menus::style());
    // File ▾, where there is no menu bar to hold its commands.
    let file =
        cfg!(not(target_os = "macos")).then(|| popup(rsx! { "File" }, "File", menus::file()));
    let rich = !c.source_view;
    let m = |k| c.marks.contains(k);
    let text = || {
        rsx! {
            {chord("B", "Bold", "tool-b", m(InlineKind::Strong), rich, "b", Code::KeyB, CMD)}
            {chord("I", "Italic", "tool-i", m(InlineKind::Emph), rich, "i", Code::KeyI, CMD)}
            {chord("U", "Underline", "tool-u", m(InlineKind::Insert), rich, "u", Code::KeyU, CMD)}
            {popup(rsx! { "Format" }, "Format", menus::format())}
            ToolGap {}
            {popup(rsx! { "Lists" }, "Lists", menus::lists_menu())}
            {popup(rsx! { "Insert" }, "Insert", menus::insert())}
        }
    };
    let undo = || {
        rsx! {
            {icon(paths::UNDO, "Undo", c.can_undo, "z", Code::KeyZ, CMD)}
            {icon(paths::REDO, "Redo", c.can_redo, "z", Code::KeyZ, CMD | SHIFT)}
        }
    };
    let view = |label: &'static str, on: bool, command: Command| {
        rsx! {
            ToggleButton { label, pressed: on, refuses_keys: true,
                onchange: move |_| app::post(AppEvent::Command(id, command.clone())),
                "{label}"
            }
        }
    };
    match props.part {
        Part::Whole => rsx! {
            Toolbar { label: "Tools",
                start: rsx! {
                    {file}
                    {style()}
                    ToolGap {}
                },
                // The views: one is always shown, as a segmented control's.
                end: rsx! {
                    {view("Reflow", c.reflow, Command::Reflow)}
                    {view("Pages", c.pages, Command::PageView)}
                    {chord("Source", "Source", "", c.source_view, true, "e", Code::KeyE, CMD)}
                    // The frontmatter, for a document that has some.
                    if c.frontmatter {
                        {view("Frontmatter", c.front, Command::Frontmatter)}
                    }
                    {popup(rsx! { "Aa" }, "Display", menus::display())}
                },
                {text()}
                ToolGap {}
                {undo()}
            }
        },
        Part::Top => {
            // The views are at the head of Aa ▾, where a phone has no room
            // for a button each.
            let mut display = menus::views();
            display.push(Node::Separator);
            display.extend(menus::display());
            rsx! {
                Toolbar { label: "Document",
                    start: file,
                    end: rsx! {
                        {undo()}
                        {popup(rsx! { "Aa" }, "Display", display)}
                    },
                    span { class: "tool-name", if c.dirty { "{c.title} •" } else { "{c.title}" } }
                }
            }
        }
        Part::Foot => rsx! {
            Toolbar { label: "Formatting",
                {style()}
                ToolGap {}
                {text()}
            }
        },
    }
}

/// Each name Style ▾ can show, the widest included.
const STYLES: [&str; 10] = [
    "Body",
    "Heading 1",
    "Heading 2",
    "Heading 3",
    "Heading 4",
    "Heading 5",
    "Heading 6",
    "Code",
    "Quote",
    "Verse",
];

/// The name of the style the caret is in.
fn style_of(c: &Chrome) -> &'static str {
    match (c.heading, c.code_block, c.blockquote, c.verse) {
        (n @ 1..=6, ..) => STYLES[n as usize],
        (_, true, ..) => "Code",
        (_, _, true, _) => "Quote",
        (.., true) => "Verse",
        _ => "Body",
    }
}

/// Style ▾'s label: `current`, over every other name hidden, so that the
/// tool is one width whatever it shows.
fn style_label(current: &'static str) -> Element {
    rsx! {
        span { class: "tool-styles",
            for name in STYLES {
                span { class: if name == current { "on" } else { "" }, "{name}" }
            }
        }
    }
}

/// The commands a toolbar's chord stands for, for tests.
#[cfg(test)]
fn bold() -> crate::commands::Command {
    crate::commands::Command::chord("b", Code::KeyB, CMD)
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        static SHOWN: std::cell::Cell<&'static str> = const { std::cell::Cell::new("Body") };
    }

    #[allow(non_snake_case)]
    fn StylePage() -> Element {
        rsx! {
            style { "{CSS}" }
            div { style: "display: flex",
                span { {style_label(SHOWN.get())} }
                span { class: "after", "B" }
            }
        }
    }

    #[test]
    fn the_tools_after_style_stay_put_whatever_style_it_shows() {
        let mut at = Vec::new();
        for name in STYLES {
            SHOWN.set(name);
            let document = crate::headless::page(StylePage, 600.0, 100.0);
            let inner = document.inner.borrow();
            let one = |sel: &str| inner.query_selector(sel).unwrap().expect(sel);
            let after = inner
                .get_node(one(".after"))
                .unwrap()
                .absolute_position(0.0, 0.0)
                .x;
            let shown = inner.get_node(one(".tool-styles > .on")).unwrap();
            assert_eq!(shown.text_content(), name);
            at.push((name, after));
        }
        let first = at[0].1;
        assert!(first > 40.0, "the label takes room: {at:?}");
        assert!(at.iter().all(|(_, x)| (x - first).abs() < 0.5), "{at:?}");
    }

    #[test]
    fn the_bold_tool_is_the_menus_bold() {
        let (_, commands) = menus::entries(&menus::bar()[3].1, None, &Default::default());
        assert_eq!(commands[0], bold());
    }
}
