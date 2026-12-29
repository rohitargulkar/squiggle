#if DEBUG
import AppKit
import SwiftUI
import SquiggleCore

/// Renders the interface to PNG files with sample data, without showing a window.
@MainActor
public enum Snapshots {
    public static func write(to folder: URL) throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        for (suffix, appearance) in [("light", NSAppearance.Name.aqua), ("dark", .darkAqua)] {
            func save(_ name: String, _ image: NSBitmapImageRep) throws {
                try image.representation(using: .png, properties: [:])?.write(to: folder.appending(path: "\(name)-\(suffix).png"))
            }
            for scene in scenes {
                let model = Sample.model()
                let page = scene.page(model)
                try save(scene.name, render(SettingsView(model: model, page: page), size: scene.size, appearance) { scene.act(model) })
            }
            for (name, stroke, message) in Sample.miniPads {
                let state = MiniPadState()
                state.stroke = stroke; state.message = message; state.strip = 2.0 / 119
                if message.match != nil, message.tone != .problem {
                    state.rest = Sample.model().configuration.makeGuesser().guesses(for: stroke).first?.rest ?? []
                }
                try save(name, render(MiniPreview(state: state), size: nil, appearance) {})
            }
            for (name, message) in Sample.messages {
                let state = HUDState()
                state.message = message
                try save(name, render(HUDPreview(state: state), size: nil, appearance) {})
            }
        }
    }

    /// The mini trackpad in each of its states.
    private struct MiniPreview: View {
        let state: MiniPadState

        var body: some View {
            let outline = RoundedRectangle(cornerRadius: MiniPadContent.cornerRadius, style: .continuous)
            MiniPadContent(state: state)
                .background(Color(nsColor: .windowBackgroundColor), in: outline)
                .overlay(outline.strokeBorder(.separator))
                .padding(20)
                .background(LinearGradient(colors: [.teal.opacity(0.5), .indigo.opacity(0.5)], startPoint: .top, endPoint: .bottom))
        }
    }

    private struct Scene {
        var name: String
        var size = NSSize(width: 760, height: 520)
        var page: (AppModel) -> SettingsView.Page?
        /// Changes made once the view is up, as the app shell would make them.
        var act: (AppModel) -> Void = { _ in }
    }

    private static func gesture(_ index: Int) -> (AppModel) -> SettingsView.Page? {
        { .gesture($0.configuration.gestures[index].id) }
    }

    private static let scenes: [Scene] = [
        Scene(name: "gesture", page: gesture(0)),
        Scene(name: "gesture-tall", size: NSSize(width: 860, height: 760), page: gesture(6)),
        Scene(name: "gesture-live", page: gesture(0)) { $0.liveStroke = Array(Sample.drawnS.prefix(30)) },
        Scene(name: "gesture-matched", page: gesture(0)) {
            $0.lastAttempt = .init(stroke: Sample.drawnS, gestureID: $0.configuration.gestures[0].id, score: 0.95)
        },
        Scene(name: "gesture-missed", page: gesture(0)) {
            $0.lastAttempt = .init(stroke: Sample.loop, gestureID: nil, score: 0.62)
        },
        Scene(name: "gesture-keys", page: gesture(7)) { $0.isPaused = true },
        Scene(name: "gesture-example-warning", size: NSSize(width: 760, height: 600), page: gesture(6)) {
            $0.startRecording(for: .example(of: $0.configuration.gestures[6].id))
            $0.recordedStroke = Sample.drawnRight
        },
        Scene(name: "new-waiting", page: { _ in .newGesture }),
        Scene(name: "new-lookalike", page: { _ in .newGesture }) { $0.recordedStroke = Sample.drawnRight },
        Scene(name: "edge", page: { _ in .edge }),
        Scene(name: "edge-narrow", page: { _ in .edge }) { $0.configuration.edge.width = 2 },
        Scene(name: "dial", page: { _ in .dial }),
        Scene(name: "gesture-apps", size: NSSize(width: 760, height: 900), page: gesture(2)),
        Scene(name: "gesture-scribble", size: NSSize(width: 760, height: 900), page: gesture(5)),
        Scene(name: "gesture-text", size: NSSize(width: 760, height: 640), page: gesture(9)),
        Scene(name: "edge-off", page: { _ in .edge }) { $0.configuration.edge.enabled = false },
    ]

    /// Lets SwiftUI settle by running the main loop, then draws the view at twice its size.
    /// With a size, the view is drawn in a titled window like the app's own.
    private static func render(_ view: some View, size: NSSize?, _ appearance: NSAppearance.Name,
                               act: () -> Void) -> NSBitmapImageRep {
        let window = OffscreenWindow(contentViewController: NSHostingController(rootView: view))
        window.styleMask = size == nil ? [.borderless] : [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
        window.title = "Squiggle"
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance(named: appearance)
        if let size { window.setContentSize(size) }
        window.setFrameOrigin(NSPoint(x: -20_000, y: -20_000))
        window.orderBack(nil)
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.4))
        act()
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.8))

        let root = window.contentView!.superview ?? window.contentView!
        let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(root.bounds.width) * 2, pixelsHigh: Int(root.bounds.height) * 2,
                                     bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                     colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        image.size = root.bounds.size
        root.cacheDisplay(in: root.bounds, to: image)
        window.close()
        return image
    }
}

/// Stays outside every display, and draws controls as in the front window without taking focus.
private final class OffscreenWindow: NSWindow {
    override func constrainFrameRect(_ frame: NSRect, to screen: NSScreen?) -> NSRect { frame }
    override var isKeyWindow: Bool { true }
    override var isMainWindow: Bool { true }
}

/// The real HUD sits on a blur of the screen behind it, which can't be drawn off screen. This stands in for it.
private struct HUDPreview: View {
    let state: HUDState

    var body: some View {
        let outline = RoundedRectangle(cornerRadius: HUDContent.cornerRadius, style: .continuous)
        HUDContent(state: state)
            .background(Color(nsColor: .windowBackgroundColor), in: outline)
            .overlay(outline.strokeBorder(.separator))
            .padding(24)
            .background(LinearGradient(colors: [.teal.opacity(0.5), .indigo.opacity(0.5)], startPoint: .top, endPoint: .bottom))
    }
}

private enum Sample {
    /// A starter shape as a finger might draw it: moved, stretched and a bit unsteady.
    static func byHand(_ shape: Stroke, at offset: Point, stretch: Double = 1) -> Stroke {
        shape.resampled(to: 46).enumerated().map { i, p in
            let t = Double(i)
            return Point(offset.x + p.x * stretch + 0.7 * sin(t * 0.55) + 0.25 * sin(t * 2.1),
                         offset.y + p.y + 0.6 * cos(t * 0.42) + 0.25 * cos(t * 1.9))
        }
    }

    static let drawnS = byHand(Shapes.s, at: Point(52, 24), stretch: 1.15)
    static let drawnRight = byHand(Shapes.right, at: Point(30, 18), stretch: 1.3)
    static let loop: Stroke = (0...60).map { i in
        let t = Double(i) / 60
        let angle = (-0.5 + 2.6 * t) * .pi
        return Point(30 + 46 * t + 14 * cos(angle), 40 + 16 * sin(angle))
    }

    @MainActor static func model() -> AppModel {
        var configuration = Configuration.starter(spotifyPath: "/Applications/Spotify.app")
        configuration.gestures += [
            Gesture(name: "Loop", examples: [loop], action: .openURL("https://calendar.google.com")),
            Gesture(name: "Screenshot", examples: [byHand([Point(4, 34), Point(34, 34), Point(6, 4), Point(38, 4)], at: Point(38, 20))],
                    action: .keystroke(KeyCombo(keyCode: 21, modifiers: 0x120000, label: "⇧⌘4"))),
            Gesture(name: "Mute", examples: [byHand([Point(4, 20), Point(46, 20)], at: Point(30, 20))], action: .mute, enabled: false),
            Gesture(name: "L", examples: [byHand([Point(8, 38), Point(8, 4), Point(30, 4)], at: Point(40, 20))],
                    action: .typeText("linkedin.com/in/your-name")),
        ]
        let model = AppModel(configuration: configuration)
        model.loadShortcutNames = { ["Start focus", "Log water"] }
        return model
    }

    @MainActor static let miniPads: [(String, Stroke, MiniPadState.Message)] = [
        ("mini-waiting", [], .waiting),
        ("mini-guess", Array(drawnS.prefix(16)), .init(text: "S · Open Spotify", detail: "Could also be Google Chrome", symbol: "scribble", match: 0.86)),
        ("mini-ready", Array(drawnS.prefix(26)), .init(text: "Open Google Chrome", detail: "Lift now, or keep going for S", symbol: "checkmark.circle", tone: .understood, match: 0.91)),
        ("mini-offtrack", loop, .init(text: "Not like any of yours", detail: "Nearest is Netflix", symbol: "questionmark.circle", tone: .problem, match: 0.58)),
        ("mini-understood", drawnS, .init(text: "S · Open Spotify", symbol: "checkmark.circle.fill", tone: .understood)),
        ("mini-missed", loop, .init(text: "No match. Closest is “Open Google Chrome”, 72%", symbol: "questionmark.circle.fill", tone: .problem)),
        ("mini-volume", [], .init(text: "Volume", symbol: "speaker.wave.2.fill", tone: .understood, level: 0.62)),
    ]

    static let messages: [(String, HUDState.Message)] = [
        ("hud-stroke", .init(title: "Open Spotify", symbol: "arrow.up.forward.app.fill", stroke: drawnS)),
        ("hud-volume", .init(title: "Volume", symbol: "speaker.wave.2.fill", level: 0.62)),
        ("hud-volume-stroke", .init(title: "Volume", symbol: "speaker.wave.3.fill",
                                    stroke: byHand(Shapes.up, at: Point(40, 20)), level: 0.75)),
        ("hud-learn", .init(title: "Draw it once more to link it to github.com", symbol: "plus.circle", stroke: loop)),
        ("hud-nearmiss", .init(title: "Not quite “v”. Once more links it to calendar.google.com", symbol: "plus.circle",
                               stroke: byHand(Shapes.down, at: Point(40, 20)))),
        ("hud-dial", .init(title: "Forward ×3", symbol: "goforward")),
        ("hud-failed", .init(title: "Spotify isn’t installed", symbol: "exclamationmark.triangle.fill", stroke: drawnS, failed: true)),
    ]
}
#endif
