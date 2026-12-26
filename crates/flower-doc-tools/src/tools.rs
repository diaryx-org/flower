//! What the tools show and do, once, for each way they are drawn: the view
//! model ([`Shown`], [`Tool`]) of the row over the keyboard, the panel, and
//! the desktop's bar. A tool that is an edit is made here, on the document;
//! the rest are the host's ([`Hands`]).

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use flower_doc::{Doc, InlineKind};

/// The panel's kind on the seam.
pub(crate) const PANEL: &str = "formatpanel";

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Menu {
    Style,
    List,
    Insert,
}

/// What the format can spell, for the tools to dim where it cannot.
#[derive(serde::Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Can {
    pub underline: bool,
    pub blockquote: bool,
    pub code_block: bool,
    pub task: bool,
    pub table: bool,
    pub footnote: bool,
    pub page_break: bool,
    pub alignment: bool,
    pub move_block: bool,
}

/// What the tools show: the caret's style, marks and block, what can be
/// done there, whether the panel is up, and the menu open over the strip.
/// The native panel reads them as JSON (`seam.rs`; `swift/Tools.swift`).
#[derive(serde::Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Shown {
    /// The caret's style as the app names it: Body, Title, Heading, Subhead,
    /// Code or Verse.
    pub style: &'static str,
    /// The heading level, 0 for none.
    pub heading: u32,
    pub quote: bool,
    pub code_block: bool,
    pub verse: bool,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub mark: bool,
    /// The caret's list item has a box.
    pub task: bool,
    /// The caret stands in a link.
    pub link: bool,
    /// The caret stands in a table.
    pub table: bool,
    /// left, center, right or justify.
    pub align: &'static str,
    pub can_undo: bool,
    pub can_redo: bool,
    /// The panel stands in the keyboard's place.
    pub panel: bool,
    pub can: Can,
    pub menu: Option<Menu>,
    /// The host chooses a photo (`Hands::on_photo`).
    pub photo: bool,
    /// What the host alone can insert.
    pub extras: Vec<Extra>,
}

/// Every tool on the row, the panel and the bar, and in their menus. The
/// native panel sends them as `{"event": …}`.
#[derive(serde::Deserialize, Clone, PartialEq)]
#[serde(tag = "event")]
pub(crate) enum Tool {
    /// Open a menu over the Blitz strip, or close it if it is open.
    Open {
        menu: Menu,
    },
    /// A heading level, or 0 for body text.
    Style {
        level: u32,
    },
    Quote,
    /// A code block.
    Code,
    InlineCode,
    Verse,
    Bullets,
    Numbers,
    Checklist,
    Indent,
    Outdent,
    MoveUp,
    MoveDown,
    Paste,
    Photo,
    /// One of the host's own, by its id.
    Host {
        id: String,
    },
    /// A horizontal rule.
    Divider,
    Footnote,
    PageBreak,
    /// A table this many columns wide, two rows under its header.
    Table {
        cols: usize,
    },
    /// A row above or below the caret's, in a table.
    TableRow {
        below: bool,
    },
    /// A column left or right of the caret's, in a table.
    TableColumn {
        right: bool,
    },
    DeleteRow,
    DeleteColumn,
    /// left, center, right or justify.
    Align {
        to: String,
    },
    Highlight,
    Strike,
    Underline,
    Bold,
    Italic,
    Link,
    Undo,
    Redo,
    /// The panel in the keyboard's place, or the keyboard back.
    Panel,
    Lower,
}

/// Something the host alone can insert — Diaryx's albums and pages, say — as
/// a row of the Insert menus, after Photo.
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct Extra {
    /// What [`Hands::on_extra`] is told.
    pub id: &'static str,
    pub label: &'static str,
    /// The row's SF Symbol, in the system's menus.
    pub symbol: &'static str,
}

/// Where a tool that is more than an edit hands off to the host.
#[derive(Clone, PartialEq)]
pub struct Hands {
    /// The document was changed: the host has its editor draw it.
    pub on_change: EventHandler<()>,
    pub on_link: EventHandler<()>,
    /// `None` where the host has no pictures to choose from, which leaves
    /// Photo out.
    pub on_photo: Option<EventHandler<()>>,
    /// Paste: the host's own, which may take a picture as an attachment.
    pub on_paste: EventHandler<()>,
    /// Put the keyboard away.
    pub on_lower: EventHandler<()>,
    /// The rows the host adds to Insert, and one of them chosen, by its id.
    pub extras: Vec<Extra>,
    pub on_extra: EventHandler<String>,
}

/// The document the tools change: the editor's
/// (`flower_doc_editor::Editor::shared_doc`), compared by pointer.
#[derive(Clone)]
pub struct SharedDoc(pub Rc<RefCell<Doc>>);

impl PartialEq for SharedDoc {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// The caret's props, and what a tool does: the view model both drawings
/// share. `panel` is the phone's; the Mac never sets it.
pub(crate) fn use_tools(doc: SharedDoc, hands: Hands) -> (Shown, Callback<Tool>) {
    let mut menu = use_signal(|| None::<Menu>);
    let mut panel = use_signal(|| false);
    let props = {
        let mut d = doc.0.borrow_mut();
        read(&mut d, *panel.read(), *menu.read(), &hands)
    };
    let send = use_callback(move |e: Tool| {
        use Tool::*;
        let hands = hands.clone();
        if apply(&mut doc.0.borrow_mut(), &e) {
            menu.set(None);
            hands.on_change.call(());
            return;
        }
        // A tool that hands off to the host.
        let mut hand = move |h: EventHandler<()>| {
            menu.set(None);
            h.call(());
        };
        match e {
            Open { menu: m } => {
                let now = *menu.peek();
                menu.set(if now == Some(m) { None } else { Some(m) });
                // One thing over the row at a time. The native panel is
                // under the row, in the keyboard's place, and stays.
                if !crate::seam::native(PANEL) {
                    panel.set(false);
                }
            }
            Panel => {
                let up = !*panel.peek();
                panel.set(up);
                menu.set(None);
            }
            Paste => hand(hands.on_paste),
            Photo => {
                if let Some(h) = hands.on_photo {
                    hand(h)
                }
            }
            Host { id } => {
                menu.set(None);
                hands.on_extra.call(id);
            }
            Link => hand(hands.on_link),
            Lower => {
                panel.set(false);
                hand(hands.on_lower)
            }
            // An edit, which `apply` made.
            _ => {}
        }
    });
    (props, send)
}

/// What the caret is in, and what can be done there.
fn read(d: &mut Doc, panel: bool, menu: Option<Menu>, hands: &Hands) -> Shown {
    let marks = d.active_inline_marks();
    let heading = d.current_heading_level();
    let (quote, code_block, verse) = (
        d.caret_in_blockquote(),
        d.caret_in_code_block(),
        d.caret_in_verse(),
    );
    let caps = d.capabilities();
    Shown {
        style: match (heading, code_block, verse) {
            (Some(1), _, _) => "Title",
            (Some(2), _, _) => "Heading",
            (Some(_), _, _) => "Subhead",
            (_, true, _) => "Code",
            (_, _, true) => "Verse",
            _ => "Body",
        },
        heading: heading.unwrap_or(0),
        quote,
        code_block,
        verse,
        bold: marks.contains(InlineKind::Strong),
        italic: marks.contains(InlineKind::Emph),
        underline: marks.contains(InlineKind::Insert),
        strike: marks.contains(InlineKind::Delete),
        code: marks.contains(InlineKind::Verbatim),
        mark: marks.contains(InlineKind::Mark),
        task: d.task_checked_at_caret().is_some(),
        link: d.link_destination_at_caret().is_some(),
        table: d.caret_in_table(),
        align: match d.alignment_at_caret() {
            Some(flower_doc::Align::Center) => "center",
            Some(flower_doc::Align::Right) => "right",
            Some(flower_doc::Align::Justify) => "justify",
            None => "left",
        },
        can_undo: d.can_undo(),
        can_redo: d.can_redo(),
        panel,
        can: Can {
            underline: caps.underline,
            blockquote: caps.blockquote,
            code_block: caps.code_block,
            task: caps.task,
            table: caps.table,
            footnote: caps.footnote,
            page_break: caps.page_break,
            alignment: caps.alignment,
            move_block: caps.move_block,
        },
        menu,
        photo: hands.on_photo.is_some(),
        extras: hands.extras.clone(),
    }
}

/// Make the edit `e` is, if it is one: whether it was.
fn apply(d: &mut Doc, e: &Tool) -> bool {
    use Tool::*;
    match e {
        // Body clears what Title, Heading, Subhead, Code and Verse set,
        // and leaves a quote, which is a layer over any of them.
        Style { level: 0 } => {
            if let Some(l) = d.current_heading_level() {
                d.toggle_heading(l)
            }
            if d.caret_in_code_block() {
                d.toggle_code_block()
            }
            if d.caret_in_verse() {
                d.toggle_verse()
            }
        }
        Style { level } => d.toggle_heading(*level),
        Quote => d.toggle_blockquote(),
        Code => d.toggle_code_block(),
        InlineCode => d.toggle(InlineKind::Verbatim),
        Verse => d.toggle_verse(),
        Bullets => d.toggle_list(false),
        Numbers => d.toggle_list(true),
        Checklist => d.toggle_task_item(),
        Indent => d.indent(),
        Outdent => d.outdent(),
        MoveUp => d.move_block_up(),
        MoveDown => d.move_block_down(),
        Divider => d.insert_thematic_break(),
        Footnote => d.insert_footnote(),
        PageBreak => d.insert_page_break(),
        Table { cols } => d.insert_table(2, (*cols).clamp(1, 8)),
        TableRow { below } => d.table_insert_row(*below),
        TableColumn { right } => d.table_insert_column(*right),
        DeleteRow => d.table_delete_row(),
        DeleteColumn => d.table_delete_column(),
        Align { to } => {
            let to = match to.as_str() {
                "center" => Some(flower_doc::Align::Center),
                "right" => Some(flower_doc::Align::Right),
                "justify" => Some(flower_doc::Align::Justify),
                _ => None,
            };
            d.set_alignment(to)
        }
        Highlight => d.toggle(InlineKind::Mark),
        Strike => d.toggle(InlineKind::Delete),
        Underline => d.toggle(InlineKind::Insert),
        Bold => d.toggle(InlineKind::Strong),
        Italic => d.toggle(InlineKind::Emph),
        Undo => {
            d.undo();
        }
        Redo => {
            d.redo();
        }
        Open { .. } | Panel | Paste | Photo | Host { .. } | Link | Lower => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hands(photo: bool, extras: Vec<Extra>) -> Hands {
        let nothing = EventHandler::new(|()| ());
        Hands {
            on_change: nothing,
            on_link: nothing,
            on_photo: photo.then_some(nothing),
            on_paste: nothing,
            on_lower: nothing,
            extras,
            on_extra: EventHandler::new(|_| ()),
        }
    }

    /// Run `f` in a runtime, which a handler is made in.
    fn hosted(f: fn()) {
        VirtualDom::new(|| rsx! {}).in_scope(ScopeId::ROOT, f);
    }

    fn doc(source: &str) -> Doc {
        Doc::from_source(source.to_string(), flower_doc::Format::Markdown).unwrap()
    }

    #[test]
    fn an_edit_is_made_and_the_hosts_own_are_left_to_it() {
        let mut d = doc("words\n");
        assert!(apply(&mut d, &Tool::Style { level: 2 }));
        assert_eq!(d.source, "## words\n");
        assert!(apply(&mut d, &Tool::Style { level: 0 }));
        assert_eq!(d.source, "words\n");
        for e in [
            Tool::Link,
            Tool::Photo,
            Tool::Paste,
            Tool::Lower,
            Tool::Panel,
            Tool::Host { id: "page".into() },
        ] {
            assert!(!apply(&mut d, &e));
        }
        assert_eq!(d.source, "words\n");
    }

    /// What `swift/Tools.swift` decodes, whose every key has to be there.
    #[test]
    fn the_native_panel_is_told_of_the_hosts_rows() {
        hosted(|| {
            let extra = Extra {
                id: "page",
                label: "Page…",
                symbol: "doc",
            };
            let props = read(&mut doc("# T\n"), true, None, &hands(false, vec![extra]));
            let json = serde_json::to_value(props).unwrap();
            assert_eq!(json["style"], "Title");
            assert_eq!(json["panel"], true);
            assert_eq!(json["photo"], false);
            assert_eq!(json["extras"][0]["symbol"], "doc");
            assert!(json["can"]["codeBlock"].is_boolean());
        });
        let e = serde_json::from_str::<Tool>(r#"{"event":"Host","id":"page"}"#).unwrap();
        assert!(e == Tool::Host { id: "page".into() });
    }
}
