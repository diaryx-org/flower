// The system's edit menu over a selection Blitz draws, mounted through the
// seam (`Seam.swift`) as `editmenu`: only the system's own Paste reads the
// pasteboard without asking ("Allow Paste"). UIKit, with no SwiftUI.

#if os(iOS)
import UIKit

// MARK: - The edit menu

struct EditMenuItem: Decodable, Equatable {
    var id: String
    var label: String
}

struct EditMenuProps: Decodable, Equatable {
    var items: [EditMenuItem]
    /// Where the selection's first line is drawn, in points from the
    /// window's top-left: x, y, width, height.
    var rect: [CGFloat]

    var target: CGRect {
        rect.count == 4 ? CGRect(x: rect[0], y: rect[1], width: rect[2], height: rect[3]) : .zero
    }
}

/// UIKit's edit menu over a selection Blitz draws: the menu iOS raises over
/// selected text, in its own glass, with the rows Rust names. It is shown
/// over the selection once it has stood still a moment, as the system's
/// is, and hidden while it moves. A row tapped goes back as
/// `{"event": "Tap", "id": …}`.
///
/// Its Paste is the system's own `paste:` command, which the menu's view
/// answers ([`EditMenuView`]): reading the pasteboard from it is a paste
/// the person asked the system for, which raises no "Allow Paste" prompt,
/// where a row of the app's own reading it would. What it read goes back as
/// `{"event": "Paste", "text": …, "html": …, "png": <file>}`. Where UIKit
/// suggests no Paste, the row is the app's own, and Rust reads.
@MainActor
final class EditMenuHost: NSObject, @preconcurrency UIEditMenuInteractionDelegate {
    private let model: SurfaceModel
    private let view = EditMenuView()
    private var interaction: UIEditMenuInteraction!
    private var shown: EditMenuProps?
    private var pending: DispatchWorkItem?
    /// What the menu is told to keep clear of: the top edge of the
    /// selection's line. UIKit places the menu by this rect, not by the
    /// source point, and stands it about 14 points above it — what Mail's
    /// text view leaves over a selection (measured on an iPhone, iOS 26, side
    /// by side).
    private static func avoiding(_ r: CGRect) -> CGRect {
        CGRect(x: r.minX, y: r.minY, width: r.width, height: 1)
    }

    init(model: SurfaceModel, in parent: UIView) {
        self.model = model
        super.init()
        view.frame = parent.bounds
        view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.offersPaste = { [weak self] in
            self?.shown?.items.contains { $0.id == "paste" } ?? false
        }
        view.pasted = { [model] fields in model.send("Paste", fields) }
        parent.addSubview(view)
        interaction = UIEditMenuInteraction(delegate: self)
        view.addInteraction(interaction)
        update()
    }

    private var props: EditMenuProps? { model.props(EditMenuProps.self) }

    func update() {
        guard let props, props != shown else { return }
        let moved = shown.map { $0.rect != props.rect } ?? true
        shown = props
        pending?.cancel()
        if moved { interaction.dismissMenu() }
        let show = DispatchWorkItem { [weak self] in
            guard let self, let p = self.shown else { return }
            // Above the selection, pointing down at it, as the system's own
            // is; left to choose, it opens down from the point, over the
            // line it is about.
            let target = Self.avoiding(p.target)
            let at = CGPoint(x: target.midX, y: target.minY)
            let config = UIEditMenuConfiguration(identifier: nil, sourcePoint: at)
            config.preferredArrowDirection = .down
            self.interaction.presentEditMenu(with: config)
        }
        pending = show
        DispatchQueue.main.asyncAfter(deadline: .now() + (moved ? 0.3 : 0), execute: show)
    }

    func remove() {
        pending?.cancel()
        interaction.dismissMenu()
        view.removeFromSuperview()
    }

    func editMenuInteraction(
        _ interaction: UIEditMenuInteraction,
        menuFor configuration: UIEditMenuConfiguration,
        suggestedActions: [UIMenuElement]
    ) -> UIMenu? {
        let systemPaste = Self.paste(in: suggestedActions)
        let items: [UIMenuElement] = (shown?.items ?? []).map { item in
            if item.id == "paste", let systemPaste { return systemPaste }
            return UIAction(title: item.label) { [model] _ in model.send("Tap", ["id": item.id]) }
        }
        return UIMenu(children: items)
    }

    /// The system's Paste among what UIKit suggests, at any depth.
    private static func paste(in elements: [UIMenuElement]) -> UIMenuElement? {
        for element in elements {
            if let command = element as? UICommand,
               command.action == #selector(UIResponderStandardEditActions.paste(_:)) {
                return command
            }
            if let menu = element as? UIMenu, let found = paste(in: menu.children) {
                return found
            }
        }
        return nil
    }

    func editMenuInteraction(
        _ interaction: UIEditMenuInteraction,
        targetRectFor configuration: UIEditMenuConfiguration
    ) -> CGRect {
        shown.map { Self.avoiding($0.target) } ?? .zero
    }
}

/// The edit menu's view: passes its touches through to the Blitz view
/// under it, and answers the system's `paste:` while the menu offers Paste, reading
/// the pasteboard there — inside the paste the person asked for — and
/// handing on what it held: the text, the HTML beside it, and a picture as
/// a PNG in a file of its own, which Rust reads and removes.
private final class EditMenuView: UIView {
    var offersPaste: () -> Bool = { false }
    var pasted: ([String: Any]) -> Void = { _ in }

    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        let hit = super.hitTest(point, with: event)
        return hit === self ? nil : hit
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        action == #selector(UIResponderStandardEditActions.paste(_:)) && offersPaste()
    }

    override func paste(_ sender: Any?) {
        let board = UIPasteboard.general
        var fields: [String: Any] = [:]
        if board.hasImages, let png = board.image?.pngData() {
            let file = FileManager.default.temporaryDirectory
                .appendingPathComponent("flower-paste-\(UUID().uuidString).png")
            // Whole or not at all: a write that failed leaves no part of it.
            do {
                try png.write(to: file, options: .atomic)
                fields["png"] = file.path
            } catch {
                try? FileManager.default.removeItem(at: file)
            }
        }
        if let data = board.data(forPasteboardType: "public.html"),
           let html = String(data: data, encoding: .utf8) {
            fields["html"] = html
        }
        if let text = board.string { fields["text"] = text }
        pasted(fields)
    }
}
#endif
