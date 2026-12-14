//! A document window's toolbar: the formatting tools of the toolbar the iOS
//! app on an iPad and Diaryx show (LeafToolbar, in `packages/leaf-swift`),
//! in its order, then the display controls.
//!
//! Style ▾ · **B** *I* U · Format ▾ · Lists ▾ · Insert ▾ · Undo Redo … Source · PDF · Pages · Reflow · Aa ▾
//!
//! Each tool is a unit button, which assistive tech reads and presses, and
//! which leaves the keys with the editor when pressed. A tool that is a key
//! binding presses its chord; a tool with a ▾ opens
//! its menu from `menus.rs` in the page's overlay, ticked and enabled by the
//! same rules as the menu bar's. Where the platform's title bar is
//! transparent over the page, the band runs up behind it, so the window's
//! controls and the document's title sit on the toolbar's colour.

use std::rc::Rc;

use dioxus::html::{Code, Key, Modifiers};
use dioxus::prelude::*;
use flower_doc::InlineKind;
use flower_doc_editor::Editor;
use unit::{Button, MenuButton, ToggleButton};

use crate::app::{self, AppEvent};
use crate::commands::{CMD, Command, SHIFT};
use crate::menus::{self, Node};
use crate::page::{Chrome, DocInit, chrome_height, toolbar, touch};

/// The toolbar's look, beside the editor's stylesheet: its colours are the
/// editor's chrome's, set for both appearances.
pub const CSS: &str = "
:root {
  --tool-on-bg: rgba(0, 0, 0, 0.10);
  --tool-hover-bg: rgba(0, 0, 0, 0.05);
}
@media (prefers-color-scheme: dark) {
  :root {
    --tool-on-bg: rgba(255, 255, 255, 0.16);
    --tool-hover-bg: rgba(255, 255, 255, 0.08);
  }
}
.toolbar { position: fixed; left: 0; right: 0; top: 0; z-index: 3; box-sizing: border-box;
           background: var(--chrome-bg); color: var(--chrome-text);
           border-bottom: 1px solid var(--field-border);
           font: 13px system-ui, -apple-system, sans-serif; white-space: nowrap; }
.toolbar .tools { position: absolute; left: 0; right: 0; bottom: 0; display: flex;
                  align-items: center; gap: 2px; padding: 0 10px; box-sizing: border-box; }
.toolbar .tool { flex-shrink: 0; height: 26px; min-width: 28px; padding: 0 7px; gap: 0; border: none;
                 border-radius: 6px; background: transparent; box-shadow: none;
                 color: inherit; font: inherit; }
.toolbar .tool:hover { background: var(--tool-hover-bg); }
.toolbar .tool.on { background: var(--tool-on-bg); }
.toolbar .tool[disabled] { opacity: 0.35; color: inherit; }
.toolbar .tool[disabled]:hover { background: transparent; }
.toolbar .icon { display: flex; align-items: center; justify-content: center; }
.toolbar .gap { flex-shrink: 0; width: 10px; }
.toolbar .grow { flex: 1; min-width: 10px; }
/* A window too narrow for every tool clips the formatting tools, never the
   document's File and Style or its views. */
.toolbar .middle { display: flex; align-items: center; gap: 2px; min-width: 0;
                   flex: 0 1 auto; overflow: hidden; }
.toolbar .b { font-weight: 700; font-family: Georgia, serif; font-size: 15px; }
.toolbar .i { font-style: italic; font-family: Georgia, serif; font-size: 15px; }
.toolbar .u { text-decoration: underline; font-family: Georgia, serif; font-size: 15px; }
.toolbar .caret { font-size: 9px; padding-left: 4px; opacity: 0.7; }
/* Style ▾ holds the name of every style in one cell, the others hidden, so that
   it is as wide as the widest whichever the caret is in, and the tools after
   it never move as the caret does. */
.toolbar .styles { display: inline-grid; justify-items: start; }
.toolbar .styles > span { grid-area: 1 / 1; visibility: hidden; }
.toolbar .styles > .on { visibility: visible; }
/* Under a finger: tools a finger can hit, and the row slides sideways under
   one where the window is too narrow for them all, none of them clipped. */
.toolbar.touch { font-size: 16px; }
.toolbar.touch .tools { gap: 4px; padding: 0 8px; overflow-x: auto; overflow-y: hidden; }
.toolbar.touch .tool { height: 40px; min-width: 40px; padding: 0 11px; border-radius: 9px; }
.toolbar.touch .middle { flex: none; overflow: visible; gap: 4px; }
.toolbar.touch .b, .toolbar.touch .i, .toolbar.touch .u { font-size: 19px; }
.toolbar.touch .caret { font-size: 11px; }";

/// An arrow turning back to the left, and its mirror.
const UNDO: &str = "M5.5 3.5 L2.5 6.5 L5.5 9.5 M2.5 6.5 H10 A3.5 3.5 0 0 1 10 13.5 H7";
const REDO: &str = "M10.5 3.5 L13.5 6.5 L10.5 9.5 M13.5 6.5 H6 A3.5 3.5 0 0 0 6 13.5 H9";

/// The toolbar's markup.
pub fn render(ed: &Editor, chrome: &Chrome) -> Element {
    rsx! { Toolbar { ed: ed.clone(), chrome: chrome.clone() } }
}

#[derive(Props, Clone)]
struct ToolbarProps {
    ed: Editor,
    chrome: Chrome,
}

impl PartialEq for ToolbarProps {
    fn eq(&self, other: &Self) -> bool {
        self.chrome == other.chrome
    }
}

#[allow(non_snake_case)]
fn Toolbar(props: ToolbarProps) -> Element {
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
            ToggleButton { class: "tool {class}", label: name, pressed: on, disabled: !enabled,
                refuses_keys: true,
                onchange: move |_| shell.key(&ed, Key::Character(ch.into()), code, mods),
                "{label}"
            }
        }
    };
    // A tool drawn as an icon, which presses a chord. The system's text faces
    // have no undo or redo arrows Blitz can find, so these are paths.
    let icon = |path: &'static str,
                name: &'static str,
                enabled: bool,
                ch: &'static str,
                code: Code,
                mods: Modifiers| {
        let (ed, shell) = (ed.clone(), shell.clone());
        rsx! {
            Button { class: "tool icon", label: name, disabled: !enabled, refuses_keys: true,
                onpress: move |_| shell.key(&ed, Key::Character(ch.into()), code, mods),
                svg { width: "16", height: "16", view_box: "0 0 16 16",
                    path { d: path, fill: "none", stroke: "currentColor", stroke_width: "1.6",
                           stroke_linecap: "round", stroke_linejoin: "round" }
                }
            }
        }
    };
    // A tool that opens one of `menus.rs`'s menus.
    let popup = |label: Element, name: &'static str, nodes: Vec<Node>| {
        let (entries, commands) = menus::entries(&nodes, Some(c), &app::app_state());
        let commands = Rc::new(commands);
        rsx! {
            MenuButton {
                class: "tool",
                label: name,
                refuses_keys: true,
                entries,
                top: Some(chrome_height() + 2.0),
                height: if touch() { 40.0 } else { 26.0 },
                onpick: move |i: usize| {
                    if let Some(cmd) = commands.get(i).cloned() {
                        app::post(AppEvent::Command(id, cmd));
                    }
                },
                {label}
                span { class: "caret", "▾" }
            }
        }
    };
    let style = style_label(style_of(c));
    // File ▾, where there is no menu bar to hold its commands.
    let file =
        cfg!(not(target_os = "macos")).then(|| popup(rsx! { "File" }, "File", menus::file()));
    let rich = !c.source_view;
    let m = |k| c.marks.contains(k);
    let height = chrome_height();
    let row = toolbar();
    let class = if touch() { "toolbar touch" } else { "toolbar" };
    rsx! {
        div { class, style: "height: {height}px",
            onmousedown: move |e: MouseEvent| e.prevent_default(),
            div { class: "tools", style: "height: {row}px",
                {file}
                {popup(style, "Style", menus::style())}
                span { class: "gap" }
                div { class: "middle",
                    {chord("B", "Bold", "b", m(InlineKind::Strong), rich, "b", Code::KeyB, CMD)}
                    {chord("I", "Italic", "i", m(InlineKind::Emph), rich, "i", Code::KeyI, CMD)}
                    {chord("U", "Underline", "u", m(InlineKind::Insert), rich, "u", Code::KeyU, CMD)}
                    {popup(rsx! { "Format" }, "Format", menus::format())}
                    span { class: "gap" }
                    {popup(rsx! { "Lists" }, "Lists", menus::lists_menu())}
                    {popup(rsx! { "Insert" }, "Insert", menus::insert())}
                    span { class: "gap" }
                    {icon(UNDO, "Undo", c.can_undo, "z", Code::KeyZ, CMD)}
                    {icon(REDO, "Redo", c.can_redo, "z", Code::KeyZ, CMD | SHIFT)}
                }
                span { class: "grow" }
                // The views: one is always shown, as a segmented control's.
                ToggleButton { class: "tool", label: "Reflow", pressed: c.reflow,
                    refuses_keys: true,
                    onchange: move |_| app::post(AppEvent::Command(id, Command::Reflow)),
                    "Reflow"
                }
                ToggleButton { class: "tool", label: "Pages", pressed: c.pages,
                    refuses_keys: true,
                    onchange: move |_| app::post(AppEvent::Command(id, Command::PageView)),
                    "Pages"
                }
                {chord("Source", "Source", "", c.source_view, true, "e", Code::KeyE, CMD)}
                // The frontmatter, for a document that has some.
                if c.frontmatter {
                    ToggleButton { class: "tool", label: "Frontmatter", pressed: c.front,
                        refuses_keys: true,
                        onchange: move |_| app::post(AppEvent::Command(id, Command::Frontmatter)),
                        "Frontmatter"
                    }
                }
                {popup(rsx! { "Aa" }, "Display", menus::display())}
            }
        }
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
        span { class: "styles",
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

    #[test]
    fn the_toolbar_is_drawn_in_colours_set_for_both_appearances() {
        let all = format!(
            "{}{CSS}",
            flower_doc_editor::stylesheet(&flower_doc_editor::Type::default())
        );
        flower_doc_editor::Palette::of(&all)
            .check()
            .expect("a whole palette");
    }

    thread_local! {
        static SHOWN: std::cell::Cell<&'static str> = const { std::cell::Cell::new("Body") };
    }

    #[allow(non_snake_case)]
    fn StylePage() -> Element {
        rsx! {
            style { "{CSS}" }
            div { class: "toolbar",
                div { class: "tools",
                    span { class: "tool", {style_label(SHOWN.get())} }
                    span { class: "tool after", "B" }
                }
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
            let shown = inner.get_node(one(".styles > .on")).unwrap();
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
