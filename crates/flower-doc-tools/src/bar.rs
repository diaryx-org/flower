//! The desktop's bar of category menus: Style, Format, Lists, Align, Insert.

use dioxus::prelude::*;

use crate::tools::{Hands, SharedDoc, Shown, Tool, use_tools};

/// The desktop's bar of category menus — Style, Format, Lists, Align,
/// Insert — for as long as a page is being written: unit's menu buttons at
/// the left of the row under the shell's bar, the audience band beside them
/// on the right.
///
/// `mac` spells the rows' chords as a Mac does; `drawing` is the row's
/// ([`FormatStrip`](fn@crate::FormatStrip)). Where the bar stands is the host's: `.fbar` is a flex row.
#[component]
pub fn FormatBar(doc: SharedDoc, hands: Hands, mac: bool, drawing: u64) -> Element {
    let (props, send) = use_tools(doc, hands);
    let menus = categories(&props, mac);
    rsx! {
        div { class: "fbar", role: "toolbar", "aria-label": "Formatting",
            for Category { name, shown, icon, enabled, rows } in menus {
                {
                    let Rows { entries, events, .. } = rows;
                    rsx! {
                        unit::MenuButton { key: "{name}", variant: unit::Variant::Ghost,
                            label: name, icon,
                            entries, height: 24.0, disabled: !enabled,
                            // The keys stay with the page, as the Mac's bar
                            // leaves them; the menu's are its own while open.
                            refuses_keys: true,
                            onpick: move |i: usize| if let Some(e) = events.get(i) { send.call(e.clone()) },
                            if let Some(shown) = shown { span { "{shown}" } }
                            unit::Icon { d: unit::icon::paths::CHEVRON_DOWN, size: 12.0 }
                        }
                    }
                }
            }
        }
    }
}

/// A menu's rows as unit draws them, and the tool each row's id is.
struct Rows {
    /// The chords are a Mac's.
    mac: bool,
    entries: Vec<unit::Entry>,
    events: Vec<Tool>,
}

impl Rows {
    fn new(mac: bool) -> Self {
        Self {
            mac,
            entries: Vec::new(),
            events: Vec::new(),
        }
    }

    fn item(&mut self, label: &str, keys: Keys, e: Tool) -> unit::Item {
        self.events.push(e);
        unit::Item::new(self.events.len() - 1, label).shortcut(keys.shown(self.mac))
    }

    /// A command.
    fn act(&mut self, label: &str, keys: Keys, enabled: bool, e: Tool) {
        let item = self.item(label, keys, e).enabled(enabled);
        self.entries.push(item.into());
    }

    /// A row ticked while what it sets is in force.
    fn tick(&mut self, label: &str, keys: Keys, on: bool, enabled: bool, e: Tool) {
        let item = self.item(label, keys, e).checked(on).enabled(enabled);
        self.entries.push(item.into());
    }

    fn line(&mut self) {
        self.entries.push(unit::Entry::Separator);
    }

    /// A menu beside this one, whose rows share this one's ids.
    fn sub(&mut self, label: &str, enabled: bool, rows: impl FnOnce(&mut Rows)) {
        let outer = std::mem::take(&mut self.entries);
        rows(self);
        let entries = std::mem::replace(&mut self.entries, outer);
        self.entries.push(unit::Entry::Submenu {
            label: label.into(),
            entries,
            enabled,
        });
    }
}

/// The chord that does what a row does, as the editor takes it
/// (flower-doc-editor's `input.rs`): the Mac's, and everyone else's.
#[derive(Clone, Copy)]
struct Keys(&'static str, &'static str);

const NO_KEYS: Keys = Keys("", "");

impl Keys {
    fn shown(self, mac: bool) -> &'static str {
        if mac { self.0 } else { self.1 }
    }
}

/// One of the bar's menus: its name, what its button spells (Style its
/// style), its icon, whether it can be opened, and its rows.
struct Category {
    name: &'static str,
    shown: Option<&'static str>,
    icon: Option<&'static str>,
    enabled: bool,
    rows: Rows,
}

/// The bar's five menus.
fn categories(p: &Shown, mac: bool) -> Vec<Category> {
    use Tool::*;
    let can = &p.can;

    let mut style = Rows::new(mac);
    style.tick(
        "Title",
        Keys("⌃1", "Ctrl+Alt+1"),
        p.heading == 1,
        true,
        Style { level: 1 },
    );
    style.tick(
        "Heading",
        Keys("⌃2", "Ctrl+Alt+2"),
        p.heading == 2,
        true,
        Style { level: 2 },
    );
    style.tick(
        "Subhead",
        Keys("⌃3", "Ctrl+Alt+3"),
        p.heading == 3,
        true,
        Style { level: 3 },
    );
    style.tick(
        "Body",
        Keys("⌃0", "Ctrl+Alt+0"),
        p.style == "Body",
        true,
        Style { level: 0 },
    );
    style.line();
    style.tick(
        "Quote",
        Keys("⇧⌘9", "Ctrl+Shift+9"),
        p.quote,
        can.blockquote,
        Quote,
    );
    style.tick(
        "Code Block",
        Keys("⌥⌘C", "Ctrl+Alt+C"),
        p.code_block,
        can.code_block,
        Code,
    );
    style.tick("Verse", NO_KEYS, p.verse, true, Verse);

    let mut format = Rows::new(mac);
    format.tick("Bold", Keys("⌘B", "Ctrl+B"), p.bold, true, Bold);
    format.tick("Italic", Keys("⌘I", "Ctrl+I"), p.italic, true, Italic);
    format.tick(
        "Underline",
        Keys("⌘U", "Ctrl+U"),
        p.underline,
        can.underline,
        Underline,
    );
    format.tick(
        "Strikethrough",
        Keys("⇧⌘X", "Ctrl+Shift+X"),
        p.strike,
        true,
        Strike,
    );
    format.tick(
        "Code",
        Keys("⇧⌘C", "Ctrl+Shift+C"),
        p.code,
        true,
        InlineCode,
    );
    format.tick(
        "Highlight",
        Keys("⇧⌘M", "Ctrl+Shift+M"),
        p.mark,
        true,
        Highlight,
    );
    format.line();
    format.act("Link…", NO_KEYS, true, Link);

    let mut lists = Rows::new(mac);
    lists.act("Bullets", Keys("⇧⌘8", "Ctrl+Shift+8"), true, Bullets);
    lists.act("Numbers", Keys("⇧⌘7", "Ctrl+Shift+7"), true, Numbers);
    lists.tick(
        "Checklist",
        Keys("⇧⌘L", "Ctrl+Shift+L"),
        p.task,
        can.task,
        Checklist,
    );
    lists.line();
    lists.act("Indent", Keys("⌘]", "Ctrl+]"), true, Indent);
    lists.act("Outdent", Keys("⌘[", "Ctrl+["), true, Outdent);
    lists.line();
    lists.act("Move Up", NO_KEYS, can.move_block, MoveUp);
    lists.act("Move Down", NO_KEYS, can.move_block, MoveDown);

    let mut align = Rows::new(mac);
    for (to, name, _) in ALIGNMENTS {
        let e = Align { to: to.into() };
        align.tick(name, NO_KEYS, p.align == to, true, e);
    }
    let worn = ALIGNMENTS
        .iter()
        .find(|a| a.0 == p.align)
        .map_or(ALIGNMENTS[0].2, |a| a.2);

    let mut insert = Rows::new(mac);
    if p.photo {
        insert.act("Photo", NO_KEYS, true, Photo);
    }
    for x in &p.extras {
        insert.act(x.label, NO_KEYS, true, Host { id: x.id.into() });
    }
    insert.act("Paste", Keys("⌘V", "Ctrl+V"), true, Paste);
    insert.line();
    insert.sub("Table", can.table, |t| {
        t.act("Insert Table", NO_KEYS, true, Table { cols: 2 });
        t.sub("Insert Table With", true, |w| {
            w.act("3 Columns", NO_KEYS, true, Table { cols: 3 });
            w.act("4 Columns", NO_KEYS, true, Table { cols: 4 });
            w.act("5 Columns", NO_KEYS, true, Table { cols: 5 });
        });
        t.line();
        t.act(
            "Insert Row Above",
            NO_KEYS,
            p.table,
            TableRow { below: false },
        );
        t.act(
            "Insert Row Below",
            NO_KEYS,
            p.table,
            TableRow { below: true },
        );
        t.act("Delete Row", NO_KEYS, p.table, DeleteRow);
        t.line();
        t.act(
            "Insert Column Left",
            NO_KEYS,
            p.table,
            TableColumn { right: false },
        );
        t.act(
            "Insert Column Right",
            NO_KEYS,
            p.table,
            TableColumn { right: true },
        );
        t.act("Delete Column", NO_KEYS, p.table, DeleteColumn);
    });
    insert.act("Divider", NO_KEYS, true, Divider);
    insert.act("Footnote", NO_KEYS, can.footnote, Footnote);
    insert.act("Page Break", NO_KEYS, can.page_break, PageBreak);

    let category = |name, shown, icon, enabled, rows| Category {
        name,
        shown,
        icon,
        enabled,
        rows,
    };
    vec![
        category("Style", Some(p.style), None, true, style),
        category("Format", Some("Format"), None, true, format),
        category("Lists", None, Some(unit::icon::paths::LIST), true, lists),
        category("Alignment", None, Some(worn), can.alignment, align),
        category("Insert", None, Some(unit::icon::paths::PLUS), true, insert),
    ]
}

/// Left, Center, Right and Justify: what `Align` takes, the row's name, and
/// the lines its button wears while it is in force.
const ALIGNMENTS: [(&str, &str, &str); 4] = [
    ("left", "Left", "M4 6h16M4 12h10M4 18h13"),
    ("center", "Center", "M4 6h16M7 12h10M5.5 18h13"),
    ("right", "Right", "M4 6h16M10 12h10M7 18h13"),
    ("justify", "Justify", "M4 6h16M4 12h16M4 18h16"),
];
