// The native half of the seam (`src/seam.rs`): one Objective-C class Rust
// mounts every native surface through, by its kind's name. The app's
// interface is Blitz's, in unit's glass; two pieces are the system's, and
// are mounted here:
//
// - `editmenu`, the edit menu over a selection (`EditMenu.swift`, UIKit),
//   because only the system's own Paste reads the pasteboard without asking;
// - `formatpanel`, the panel `Aa` puts in the keyboard's place
//   (`Panel.swift`, SwiftUI in a `UIInputView`), because only an input view
//   stands where the keyboard stood, at its height, with its backdrop and
//   its clicks.
//
//     FlowerSeam.setSink:                     — every event, (id, JSON)
//     FlowerSeam.supports:                    — the kinds above
//     FlowerSeam.mountKind:place:props:id:    — on screen; nil if no window
//     surface.update:                         — new props
//     surface.unmount                         — off screen
//
// A surface holds no state Rust does not: the props Rust sent, as JSON, and
// a way to send an event back.

#if os(iOS)
import Combine
import UIKit

/// Named by Rust so the linker keeps this module's object — and the class —
/// out of the static library.
@_cdecl("flower_seam_link")
public func flowerSeamLink() {}

// MARK: - What a surface sees

@MainActor
final class SurfaceModel: ObservableObject {
    @Published var json: Data
    let id: UInt64

    init(json: Data, id: UInt64) {
        self.json = json
        self.id = id
    }

    /// The props, as the surface's own type.
    func props<P: Decodable>(_ type: P.Type) -> P? {
        try? JSONDecoder().decode(P.self, from: json)
    }

    /// An event, `{"event": name, ...fields}`: the serde enum Rust reads.
    func send(_ event: String, _ fields: [String: Any] = [:]) {
        var all = fields
        all["event"] = event
        guard let data = try? JSONSerialization.data(withJSONObject: all),
              let text = String(data: data, encoding: .utf8) else { return }
        seamSink?(id, text as NSString)
    }
}

/// Where every event goes: the block Rust hands `FlowerSeam.setSink:`.
@MainActor var seamSink: ((UInt64, NSString) -> Void)?

// MARK: - The class Rust calls

@objc(FlowerSeam)
@MainActor
public final class FlowerSeam: NSObject {
    private let model: SurfaceModel
    private var editMenu: EditMenuHost?
    /// This surface is the formatting panel, up while its props say so.
    private var panel = false

    private init(model: SurfaceModel) {
        self.model = model
    }

    @objc public static func setSink(_ sink: @escaping @convention(block) (UInt64, NSString) -> Void) {
        seamSink = sink
    }

    @objc public static func supports(_ kind: String) -> Bool {
        kind == "editmenu" || kind == "formatpanel"
    }

    @objc(mountKind:place:props:id:)
    public static func mount(kind: String, place: String, props: String, id: UInt64) -> FlowerSeam? {
        guard supports(kind), let root = rootController() else { return nil }
        let surface = FlowerSeam(model: SurfaceModel(json: Data(props.utf8), id: id))
        if kind == "editmenu" {
            surface.editMenu = EditMenuHost(model: surface.model, in: root.view)
        } else {
            surface.panel = true
            surface.showPanel()
        }
        return surface
    }

    @objc public func update(_ props: String) {
        let data = Data(props.utf8)
        if model.json != data { model.json = data }
        editMenu?.update()
        if panel { showPanel() }
    }

    @objc public func unmount() {
        editMenu?.remove()
        editMenu = nil
        if panel { KeyboardPanel.shared.show(false, model: model) }
    }

    /// The panel follows the props: up while Rust says so.
    private func showPanel() {
        let up = model.props(StripProps.self)?.panel ?? false
        KeyboardPanel.shared.show(up, model: model)
    }

    private static func rootController() -> UIViewController? {
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            guard let window = scene.keyWindow ?? scene.windows.first else { continue }
            return window.rootViewController
        }
        return nil
    }
}
#endif
