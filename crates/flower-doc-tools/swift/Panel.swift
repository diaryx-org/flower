// The panel that takes the keyboard's place when `Aa` is pressed on the row
// over it (Blitz's, `src/strip.rs`), mounted through the seam
// (`Seam.swift`) as `formatpanel`: Bear's
// layout — keys the size and shape of the system's, white for formatting
// and grey for typing, six across and four down. The row holds the tools
// used mid-sentence; this holds the rest, so nothing has to be reached by
// scrolling.
//
// **It is still a keyboard.** Delete, Space and Return are on it, sent
// through winit's view's own `insertText:` and `deleteBackward` — the
// methods the system keyboard calls — so they are the same keystrokes to
// the editor: one undo history, Return continuing a list. Each fires on
// touch-down, and Delete repeats while held.
//
// **The swap is an input view.** The panel is the input view of winit's
// view (the first responder the keyboard types into) while it is up, and
// the row stays over it, pinned to the keyboard layout guide, which follows
// an input view as it follows the keyboard. Swapping is `reloadInputViews()`
// on a view that stays first responder, so the caret and the selection
// survive. winit's view names no `inputView`, so the getter is added to its
// class once, answering with whatever panel is up. The panel is as tall as
// the keyboard it replaces, measured the last time the keyboard was up, so
// the page does not jump when the two swap.

#if os(iOS)
import ObjectiveC
import SwiftUI
import UIKit

@MainActor
final class KeyboardPanel {
    static let shared = KeyboardPanel()

    /// The panel up now, which winit's view answers `inputView` with.
    private(set) var current: PanelInputView?
    private weak var responder: UIView?
    /// The system keyboard's height, by orientation, the last time it was up.
    private var heights: [Bool: CGFloat] = [:]
    private var observer: NSObjectProtocol?

    private init() {
        observer = NotificationCenter.default.addObserver(
            forName: UIResponder.keyboardWillChangeFrameNotification, object: nil, queue: .main
        ) { note in
            guard let frame = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
            MainActor.assumeIsolated { KeyboardPanel.shared.note(frame) }
        }
    }

    /// Up or down, over the editor `model` is the row of.
    func show(_ up: Bool, model: SurfaceModel) {
        guard let view = Self.textView() else { return }
        responder = view
        if up {
            if current == nil {
                Self.hook(view)
                let panel = PanelInputView(model: model)
                panel.fit(height: height(in: view))
                current = panel
                if view.isFirstResponder { view.reloadInputViews() }
            }
        } else if current != nil {
            current = nil
            if view.isFirstResponder { view.reloadInputViews() }
        }
    }

    /// Type as the keyboard would.
    func type(_ text: String) {
        (responder as? UIKeyInput)?.insertText(text)
    }

    func deleteBackward() {
        (responder as? UIKeyInput)?.deleteBackward()
    }

    // MARK: the keyboard's height

    /// The system keyboard's frame from a notification, kept while it is the
    /// system's (no panel up) and on screen, and taller than a hardware
    /// keyboard's sliver.
    private func note(_ frame: CGRect) {
        guard current == nil, let window = responder?.window ?? Self.textView()?.window else { return }
        guard frame.minY < window.screen.bounds.maxY - 1, frame.height > 120 else { return }
        heights[landscape(window)] = frame.height
    }

    private func height(in view: UIView) -> CGFloat {
        let bounds = view.window?.bounds ?? view.bounds
        let wide = view.window.map(landscape) ?? (bounds.width > bounds.height)
        let fallback = wide ? min(max(bounds.height * 0.5, 160), 220) : min(max(bounds.height * 0.38, 216), 336)
        return heights[wide] ?? fallback
    }

    private func landscape(_ window: UIWindow) -> Bool {
        switch window.windowScene?.effectiveGeometry.interfaceOrientation {
        case .landscapeLeft?, .landscapeRight?: true
        case .portrait?, .portraitUpsideDown?: false
        default: window.bounds.width > window.bounds.height
        }
    }

    // MARK: winit's view

    /// The view the keyboard types into: the root controller's, which is
    /// winit's.
    private static func textView() -> UIView? {
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            if let view = (scene.keyWindow ?? scene.windows.first)?.rootViewController?.view {
                return view
            }
        }
        return nil
    }

    private static var hooked = Set<ObjectIdentifier>()

    /// Give `view`'s class an `inputView` getter answering with the panel
    /// up, or nil — the system keyboard. Once per class.
    private static func hook(_ view: UIView) {
        let cls: AnyClass = Swift.type(of: view)
        guard hooked.insert(ObjectIdentifier(cls)).inserted else { return }
        let getter: @convention(block) (AnyObject) -> UIView? = { _ in
            MainActor.assumeIsolated { KeyboardPanel.shared.current }
        }
        let sel = #selector(getter: UIResponder.inputView)
        class_replaceMethod(cls, sel, imp_implementationWithBlock(getter), "@@:")
    }
}

/// The panel as an input view: the keyboard's own backdrop, the grid over
/// it. `UIInputViewAudioFeedback` lets its keys click as the keyboard's do.
final class PanelInputView: UIInputView, UIInputViewAudioFeedback {
    private let hosting: UIHostingController<PanelView>

    init(model: SurfaceModel) {
        hosting = UIHostingController(rootView: PanelView(model: model))
        super.init(frame: CGRect(x: 0, y: 0, width: 320, height: 260), inputViewStyle: .keyboard)
        // The height is the keyboard's, not the keys'.
        allowsSelfSizing = false
        autoresizingMask = [.flexibleWidth]
        hosting.view.backgroundColor = .clear
        hosting.view.translatesAutoresizingMaskIntoConstraints = false
        addSubview(hosting.view)
        NSLayoutConstraint.activate([
            hosting.view.leadingAnchor.constraint(equalTo: leadingAnchor),
            hosting.view.trailingAnchor.constraint(equalTo: trailingAnchor),
            hosting.view.topAnchor.constraint(equalTo: topAnchor),
            hosting.view.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    var enableInputClicksWhenVisible: Bool { true }

    func fit(height: CGFloat) {
        frame.size.height = height
    }
}

/// The grid: every key a tool from `Tools`, apart from the three that type.
struct PanelView: View {
    @ObservedObject var model: SurfaceModel

    @ScaledMetric(relativeTo: .body) private var typeScale: CGFloat = 1

    var body: some View {
        let t = Tools(model)
        GeometryReader { proxy in
            let g = PanelGrid(size: proxy.size)
            VStack(spacing: g.rowGap) {
                HStack(spacing: g.columnGap) {
                    key(t.style, g).accessibilityValue(t.styleValue)
                    key(t.bold, g)
                    key(t.italic, g)
                    key(t.underline, g)
                    key(t.strike, g)
                    TypingKey(symbol: "delete.left", label: "Delete", repeats: true,
                              size: g.size(span: 1), glyph: glyph) { KeyboardPanel.shared.deleteBackward() }
                }
                HStack(spacing: g.columnGap) {
                    key(t.list, g)
                    key(t.checklist, g)
                    key(t.quote, g)
                    key(t.code, g)
                    key(t.highlight, g)
                    key(t.link, g)
                }
                HStack(spacing: g.columnGap) {
                    key(t.align, g)
                    key(t.outdent, g)
                    key(t.indent, g)
                    key(t.moveUp, g)
                    key(t.moveDown, g)
                    key(t.photo, g)
                }
                HStack(spacing: g.columnGap) {
                    key(t.insert, g)
                    key(t.undo, g)
                    key(t.redo, g)
                    TypingKey(symbol: "space", label: "Space", size: g.size(span: 2), glyph: glyph) {
                        KeyboardPanel.shared.type(" ")
                    }
                    TypingKey(symbol: "return", label: "Return", size: g.size(span: 1), glyph: glyph) {
                        KeyboardPanel.shared.type("\n")
                    }
                }
            }
            .padding(g.inset)
            .frame(width: proxy.size.width, height: proxy.size.height)
        }
    }

    private var glyph: CGFloat { 20 * min(typeScale, 1.6) }

    /// A formatting key: a button, or a menu when the tool has variants.
    @ViewBuilder
    private func key(_ item: ToolItem, _ g: PanelGrid) -> some View {
        let size = g.size(span: 1)
        Group {
            if let variants = item.variants {
                if let action = item.action {
                    Menu { variants } label: {
                        PanelKeyFace(item: item, typing: false, pressed: false, glyph: glyph)
                    } primaryAction: {
                        UIDevice.current.playInputClick()
                        action()
                    }
                    .accessibilityHint("Touch and hold for more options.")
                } else {
                    Menu { variants } label: {
                        PanelKeyFace(item: item, typing: false, pressed: false, glyph: glyph)
                    }
                }
            } else {
                Button {
                    UIDevice.current.playInputClick()
                    item.action?()
                } label: {
                    PanelKeyFace(item: item, typing: false, pressed: false, glyph: glyph)
                }
                .buttonStyle(PanelKeyStyle(item: item, glyph: glyph))
            }
        }
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .frame(width: size.width, height: size.height)
        .disabled(!item.enabled)
        .accessibilityLabel(item.label)
        .accessibilityAddTraits(item.active ? .isSelected : [])
    }
}

/// Six keys across and four down, with the keyboard's gaps between them.
struct PanelGrid {
    let size: CGSize
    var inset: CGFloat { 6 }
    var columnGap: CGFloat { 6 }
    var rowGap: CGFloat { 8 }

    private var keyWidth: CGFloat { max(0, (size.width - 2 * inset - 5 * columnGap) / 6) }
    private var keyHeight: CGFloat { max(0, (size.height - 2 * inset - 3 * rowGap) / 4) }

    /// A key `span` columns wide: Space takes two.
    func size(span: Int) -> CGSize {
        let span = CGFloat(span)
        return CGSize(width: keyWidth * span + columnGap * (span - 1), height: keyHeight)
    }
}

/// A key: the keyboard's rounded key and its one-point shadow, the glyph, a
/// ▾ in the corner for a key with variants, and the accent over a tool in
/// force.
struct PanelKeyFace: View {
    let item: ToolItem
    let typing: Bool
    let pressed: Bool
    let glyph: CGFloat

    var body: some View {
        ZStack(alignment: .bottomTrailing) {
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(Color(fill))
                .shadow(color: Color(PanelColours.shadow), radius: 0, x: 0, y: 1)
            if item.active {
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(Color.accentColor.opacity(0.18))
            }
            face.frame(maxWidth: .infinity, maxHeight: .infinity)
            if item.variants != nil {
                Image(systemName: "arrowtriangle.down.fill")
                    .font(.system(size: max(5, glyph * 0.3)))
                    .foregroundStyle(.secondary)
                    .padding(5)
            }
        }
        .foregroundStyle(!item.enabled ? Color.secondary.opacity(0.5)
                         : item.active ? Color.accentColor : Color.primary)
        .contentShape(Rectangle())
    }

    @ViewBuilder private var face: some View {
        switch item.glyph {
        case .symbol(let name):
            Image(systemName: name).font(.system(size: glyph))
        case .text(let text):
            Text(text)
                .font(.system(size: glyph * 0.8, weight: .medium))
                .lineLimit(1)
                .minimumScaleFactor(0.5)
                .padding(.horizontal, 4)
        }
    }

    /// A pressed formatting key takes the typing keys' grey, and a pressed
    /// typing key the formatting keys' white, as the system's keys answer.
    private var fill: UIColor {
        typing == pressed ? PanelColours.formatKey : PanelColours.typingKey
    }
}

/// The system keyboard's key colours, light and dark.
enum PanelColours {
    static let formatKey = UIColor { $0.userInterfaceStyle == .dark ? UIColor(white: 0.42, alpha: 1) : .white }
    static let typingKey = UIColor {
        $0.userInterfaceStyle == .dark ? UIColor(white: 0.27, alpha: 1)
            : UIColor(red: 0.67, green: 0.69, blue: 0.73, alpha: 1)
    }
    static let shadow = UIColor { UIColor(white: 0, alpha: $0.userInterfaceStyle == .dark ? 0.6 : 0.3) }
}

private struct PanelKeyStyle: ButtonStyle {
    let item: ToolItem
    let glyph: CGFloat

    func makeBody(configuration: Configuration) -> some View {
        PanelKeyFace(item: item, typing: false, pressed: configuration.isPressed, glyph: glyph)
    }
}

/// Delete, Space, Return: fired on touch-down, as a key is, and Delete
/// repeating while held. The first press fires from the gesture's first
/// update, so a tap quick enough to fold down and up into one is not lost;
/// `held` is `@GestureState`, which a cancelled touch resets too, so no path
/// leaves Delete repeating with no finger down.
private struct TypingKey: View {
    let symbol: String
    let label: String
    var repeats = false
    let size: CGSize
    let glyph: CGFloat
    let fire: () -> Void

    @GestureState private var held = false
    @State private var timer: Timer?

    var body: some View {
        PanelKeyFace(item: ToolItem(id: symbol, glyph: .symbol(symbol), label: label),
                     typing: true, pressed: held, glyph: glyph)
            .frame(width: size.width, height: size.height)
            .gesture(DragGesture(minimumDistance: 0).updating($held) { _, held, _ in
                guard !held else { return }
                held = true
                DispatchQueue.main.async { press() }
            })
            .onChange(of: held) { _, down in
                if down, repeats { start() } else if !down { stop() }
            }
            .onDisappear(perform: stop)
            .accessibilityElement()
            .accessibilityLabel(label)
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { press() }
    }

    private func press() {
        UIDevice.current.playInputClick()
        fire()
    }

    /// The keyboard's cadence: a pause a tap never reaches, then eleven a
    /// second.
    private func start() {
        stop()
        let t = Timer(fire: Date().addingTimeInterval(0.45), interval: 0.09, repeats: true) { _ in
            MainActor.assumeIsolated {
                guard held else { return stop() }
                press()
            }
        }
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    private func stop() {
        timer?.invalidate()
        timer = nil
    }
}
#endif
