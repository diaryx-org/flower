// Every formatting tool the panel offers (`Panel.swift`), defined once: what a
// tool is called, its glyph, when it lights and when it is dark, and the event
// it sends. Rust (`src/tools.rs`) makes every change; a tool only sends its
// event.
//
// A tool may have *variants*: the menu behind a ▾. With a primary action as
// well (List, Code), a tap runs it and a press-and-hold opens the rest; with
// none (Style, Align, Insert), a tap opens the menu, since none of its rows
// is the obvious one.

#if os(iOS)
import SwiftUI

/// What the format can spell (`tools.rs`'s `Can`).
struct StripCan: Decodable {
    var underline = true
    var blockquote = true
    var codeBlock = true
    var task = true
    var table = true
    var footnote = true
    var pageBreak = true
    var alignment = true
    var moveBlock = true
}

/// The caret's style, marks and block, and what can be done there
/// (`tools.rs`'s `Shown`).
struct StripProps: Decodable {
    var style = "Body"
    var heading = 0
    var quote = false
    var codeBlock = false
    var verse = false
    var bold = false
    var italic = false
    var underline = false
    var strike = false
    var code = false
    var mark = false
    var task = false
    var link = false
    var table = false
    var align = "left"
    var canUndo = false
    var canRedo = false
    var panel = false
    var can = StripCan()
    var photo = false
    var extras: [StripExtra] = []
}

/// What the host alone can insert (`tools.rs`'s `Extra`).
struct StripExtra: Decodable, Identifiable {
    var id: String
    var label: String
    var symbol: String
}

enum ToolGlyph: Hashable {
    case symbol(String)
    case text(String)
}

/// One tool, resolved against the props as they are now.
struct ToolItem: Identifiable {
    let id: String
    var glyph: ToolGlyph
    /// The accessibility name, the tooltip, and a menu row's title.
    var label: String
    /// Lit with the accent, and ticked as a menu row.
    var active = false
    /// Dimmed and inert where false, and kept in its place.
    var enabled = true
    /// A menu row for it is a toggle, ticked while `active`.
    var toggles = false
    /// What a tap does. Nil for a tool that is only its variants.
    var action: (() -> Void)?
    /// The rows behind the ▾. Nil for a plain button.
    var variants: AnyView?
}

@MainActor
struct Tools {
    let p: StripProps
    let model: SurfaceModel

    init(_ model: SurfaceModel) {
        self.model = model
        p = model.props(StripProps.self) ?? StripProps()
    }

    private func send(_ event: String, _ fields: [String: Any] = [:]) -> () -> Void {
        { [model] in model.send(event, fields) }
    }

    // MARK: inline marks

    var bold: ToolItem { mark("bold", "bold", "Bold", p.bold, "Bold") }
    var italic: ToolItem { mark("italic", "italic", "Italic", p.italic, "Italic") }

    var underline: ToolItem {
        var item = mark("underline", "underline", "Underline", p.underline, "Underline")
        item.enabled = p.can.underline
        return item
    }

    var strike: ToolItem { mark("strikethrough", "strikethrough", "Strikethrough", p.strike, "Strike") }

    var highlight: ToolItem { mark("highlight", "highlighter", "Highlight", p.mark, "Highlight") }

    /// Inline code, with Code Block as its variant: one idea at two sizes.
    var code: ToolItem {
        var item = mark("code", "chevron.left.forwardslash.chevron.right", "Code", p.code, "InlineCode")
        item.variants = AnyView(ToolMenuRow(item: codeBlock))
        return item
    }

    /// Lit while the caret stands in a link. The page asks where it goes.
    var link: ToolItem {
        ToolItem(id: "link", glyph: .symbol("link"), label: "Link", active: p.link, action: send("Link"))
    }

    // MARK: block styles

    /// The caret's style by name, and the menu that changes it. A quote is a
    /// layer over any of them, so it ticks on its own and the name wears an
    /// opening quote mark.
    var style: ToolItem {
        let rows = Group {
            ToolMenuRow(item: heading(1, "Title"))
            ToolMenuRow(item: heading(2, "Heading"))
            ToolMenuRow(item: heading(3, "Subhead"))
            ToolMenuRow(item: paragraph)
            Divider()
            ToolMenuRow(item: quote)
            ToolMenuRow(item: codeBlock)
            ToolMenuRow(item: verse)
        }
        return ToolItem(id: "style", glyph: .text(styleName), label: "Style", variants: AnyView(rows))
    }

    var styleName: String { p.quote ? Self.quoteMark + p.style : p.style }

    /// What VoiceOver says for the Style key.
    var styleValue: String { p.quote ? "\(p.style), Quote" : p.style }

    static let quoteMark = "\u{201C}"

    func heading(_ level: Int, _ name: String) -> ToolItem {
        ToolItem(id: "heading-\(level)", glyph: .text(name), label: name,
                 active: p.heading == level, toggles: true, action: send("Style", ["level": level]))
    }

    var paragraph: ToolItem {
        ToolItem(id: "body", glyph: .symbol("paragraphsign"), label: "Body",
                 active: p.style == "Body", toggles: true, action: send("Style", ["level": 0]))
    }

    var quote: ToolItem {
        ToolItem(id: "quote", glyph: .symbol("quote.opening"), label: "Quote",
                 active: p.quote, enabled: p.can.blockquote, toggles: true, action: send("Quote"))
    }

    var codeBlock: ToolItem {
        ToolItem(id: "code-block", glyph: .symbol("curlybraces"), label: "Code Block",
                 active: p.codeBlock, enabled: p.can.codeBlock, toggles: true, action: send("Code"))
    }

    var verse: ToolItem {
        ToolItem(id: "verse", glyph: .symbol("line.3.horizontal.decrease"), label: "Verse",
                 active: p.verse, toggles: true, action: send("Verse"))
    }

    // MARK: lists and structure

    /// Bullets as the tap, and the rest as variants.
    var list: ToolItem {
        let rows = Group {
            ToolMenuRow(item: bullets)
            ToolMenuRow(item: numbers)
            ToolMenuRow(item: checklist)
            Divider()
            ToolMenuRow(item: indent)
            ToolMenuRow(item: outdent)
        }
        return ToolItem(id: "list", glyph: .symbol("list.bullet"), label: "List",
                        action: send("Bullets"), variants: AnyView(rows))
    }

    var bullets: ToolItem {
        ToolItem(id: "bullets", glyph: .symbol("list.bullet"), label: "Bullets", action: send("Bullets"))
    }

    var numbers: ToolItem {
        ToolItem(id: "numbers", glyph: .symbol("list.number"), label: "Numbers", action: send("Numbers"))
    }

    var checklist: ToolItem {
        ToolItem(id: "checklist", glyph: .symbol("checklist"), label: "Checklist",
                 active: p.task, enabled: p.can.task, toggles: true, action: send("Checklist"))
    }

    var indent: ToolItem {
        ToolItem(id: "indent", glyph: .symbol("increase.indent"), label: "Indent", action: send("Indent"))
    }

    var outdent: ToolItem {
        ToolItem(id: "outdent", glyph: .symbol("decrease.indent"), label: "Outdent", action: send("Outdent"))
    }

    var moveUp: ToolItem {
        ToolItem(id: "move-up", glyph: .symbol("arrow.up.to.line"), label: "Move Up",
                 enabled: p.can.moveBlock, action: send("MoveUp"))
    }

    var moveDown: ToolItem {
        ToolItem(id: "move-down", glyph: .symbol("arrow.down.to.line"), label: "Move Down",
                 enabled: p.can.moveBlock, action: send("MoveDown"))
    }

    // MARK: alignment

    /// Left, Center, Right, Justify, wearing the alignment in force.
    var align: ToolItem {
        let rows = Group {
            ForEach(Self.alignments, id: \.0) { to, name, symbol in
                ToolMenuRow(item: ToolItem(id: "align-\(to)", glyph: .symbol(symbol), label: name,
                                           active: p.align == to, toggles: true,
                                           action: send("Align", ["to": to])))
            }
        }
        let symbol = Self.alignments.first { $0.0 == p.align }?.2 ?? "text.alignleft"
        return ToolItem(id: "align", glyph: .symbol(symbol), label: "Alignment",
                        enabled: p.can.alignment, variants: AnyView(rows))
    }

    static let alignments = [
        ("left", "Left", "text.alignleft"), ("center", "Center", "text.aligncenter"),
        ("right", "Right", "text.alignright"), ("justify", "Justify", "text.justify"),
    ]

    // MARK: insert

    /// What is written into the page rather than restyling what is there.
    var insert: ToolItem {
        let rows = Group {
            // With its symbol, as every other row of this menu has.
            if p.photo {
                Button("Photo", systemImage: "photo", action: send("Photo"))
            }
            ForEach(p.extras) { extra in
                Button(extra.label, systemImage: extra.symbol, action: send("Host", ["id": extra.id]))
            }
            Button("Paste", systemImage: "doc.on.clipboard", action: send("Paste"))
            Divider()
            Menu("Table", systemImage: "tablecells") { tableRows }
                .disabled(!p.can.table)
            Button("Divider", systemImage: "minus", action: send("Divider"))
            Button("Footnote", systemImage: "textformat.superscript", action: send("Footnote"))
                .disabled(!p.can.footnote)
            Button("Page Break", systemImage: "arrow.down.to.line", action: send("PageBreak"))
                .disabled(!p.can.pageBreak)
        }
        return ToolItem(id: "insert", glyph: .symbol("plus"), label: "Insert", variants: AnyView(rows))
    }

    var photo: ToolItem {
        ToolItem(id: "photo", glyph: .symbol("photo"), label: "Photo",
                 enabled: p.photo, action: send("Photo"))
    }

    /// A new table, then what can be done to the one the caret is in.
    @ViewBuilder var tableRows: some View {
        Button("Insert Table", action: send("Table", ["cols": 2]))
        Menu("Insert Table With") {
            ForEach(3...5, id: \.self) { n in
                Button("\(n) Columns", action: send("Table", ["cols": n]))
            }
        }
        Divider()
        Group {
            Button("Insert Row Above", action: send("TableRow", ["below": false]))
            Button("Insert Row Below", action: send("TableRow", ["below": true]))
            Button("Delete Row", action: send("DeleteRow"))
            Divider()
            Button("Insert Column Left", action: send("TableColumn", ["right": false]))
            Button("Insert Column Right", action: send("TableColumn", ["right": true]))
            Button("Delete Column", action: send("DeleteColumn"))
        }
        .disabled(!p.table)
    }

    // MARK: history

    var undo: ToolItem {
        ToolItem(id: "undo", glyph: .symbol("arrow.uturn.backward"), label: "Undo",
                 enabled: p.canUndo, action: send("Undo"))
    }

    var redo: ToolItem {
        ToolItem(id: "redo", glyph: .symbol("arrow.uturn.forward"), label: "Redo",
                 enabled: p.canRedo, action: send("Redo"))
    }

    private func mark(_ id: String, _ symbol: String, _ label: String, _ on: Bool, _ event: String) -> ToolItem {
        ToolItem(id: id, glyph: .symbol(symbol), label: label, active: on, toggles: true, action: send(event))
    }
}

/// A tool as a menu row: a submenu for a tool that is only its variants, a
/// toggle ticked while `active` for one with a state, a command otherwise.
struct ToolMenuRow: View {
    let item: ToolItem

    var body: some View {
        if let variants = item.variants, item.action == nil {
            Menu(item.label) { variants }
                .disabled(!item.enabled)
        } else if item.toggles {
            Toggle(item.label, isOn: Binding(get: { item.active }, set: { _ in item.action?() }))
                .disabled(!item.enabled)
        } else {
            Button(item.label) { item.action?() }
                .disabled(!item.enabled)
        }
    }
}
#endif
