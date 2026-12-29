import AppKit
import SwiftUI
import SquiggleCore

/// A small trackpad at the bottom left of the screen that shows what Squiggle sees and what it makes of it.
@MainActor
public final class MiniPad {
    public enum Tone: Sendable { case plain, understood, problem }

    /// What an unfinished drawing looks like so far.
    public struct Progress {
        public var text: String
        public var detail: String
        /// 0...1, on the recognizer's scale.
        public var match: Double
        public var tone: Tone
        /// Where the line would go next, shown as dots.
        public var rest: Stroke

        public init(text: String, detail: String = "", match: Double, tone: Tone, rest: Stroke = []) {
            self.text = text; self.detail = detail; self.match = match; self.tone = tone; self.rest = rest
        }
    }

    private let state = MiniPadState()
    private var panel: NSPanel?
    private var readUntil = Date.distantPast

    public private(set) var isVisible = false

    public init() {}

    /// Appears empty, ready for a drawing. `strip` is the volume strip's share of the width, if it is on.
    public func show(padSize: Point, strip: Double?) {
        guard !isVisible else { return }
        isVisible = true
        clear()
        state.padSize = padSize
        state.strip = strip

        let panel = self.panel ?? makePanel()
        if let screen = OverlayPanel.screenWithPointer, let size = panel.contentView?.fittingSize {
            let area = screen.visibleFrame
            panel.setFrame(NSRect(origin: NSPoint(x: area.minX + 20, y: area.minY + 20), size: size), display: true)
            panel.invalidateShadow()
        }
        panel.orderFrontRegardless()
        fade(panel, to: 1)
    }

    /// The finger is moving.
    public func draw(_ stroke: Stroke) {
        guard isVisible else { return }
        state.stroke = stroke
        if stroke.count < 3 || state.message == .waiting { show(nil) }
    }

    /// What the line looks like so far, or nil when it's too early to say.
    public func show(_ progress: Progress?) {
        guard isVisible else { return }
        let rest = progress?.rest ?? []
        if state.rest != rest { state.rest = rest }
        let symbol = switch progress?.tone {
        case .understood: "checkmark.circle"
        case .problem: "questionmark.circle"
        default: "scribble"
        }
        let message = progress.map {
            MiniPadState.Message(text: $0.text, detail: $0.detail, symbol: symbol, tone: $0.tone, match: $0.match)
        } ?? .drawing
        if state.message != message { state.message = message }
    }

    /// The outcome, which stays long enough to read even if the hotkey is let go. `stroke` replaces the ink when given.
    public func tell(_ text: String, symbol: String, tone: Tone, stroke: Stroke? = nil, level: Double? = nil) {
        guard isVisible else { return }
        if let stroke { state.stroke = stroke }
        state.rest = []
        let message = MiniPadState.Message(text: text, symbol: symbol, tone: tone, level: level)
        readUntil = Date(timeIntervalSinceNow: max(1.1, Double(text.count) * 0.055))
        guard state.message != message else { return }
        state.message = message
        // Volume changes many times a second, and can be heard anyway.
        if level == nil { OverlayPanel.announce(text) }
    }

    /// Back to an empty pad.
    public func clear() {
        guard isVisible else { return }
        state.stroke = []
        state.rest = []
        state.message = .waiting
        readUntil = .distantPast
    }

    /// Call repeatedly once the hotkey is up: hides as soon as the last outcome has had time to be read.
    public func release() {
        if isVisible, Date() >= readUntil { hide() }
    }

    public func hide() {
        guard isVisible, let panel else { return }
        isVisible = false
        fade(panel, to: 0) { [weak self] in
            // It may have been shown again during the fade.
            if self?.isVisible == false { panel.orderOut(nil) }
        }
    }

    private func fade(_ panel: NSPanel, to alpha: CGFloat, then: @escaping @MainActor () -> Void = {}) {
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0.14
            panel.animator().alphaValue = alpha
        } completionHandler: {
            MainActor.assumeIsolated { then() }
        }
    }

    private func makePanel() -> NSPanel {
        let panel = OverlayPanel.make(content: NSHostingView(rootView: MiniPadContent(state: state)), cornerRadius: MiniPadContent.cornerRadius)
        self.panel = panel
        return panel
    }
}

@MainActor
final class MiniPadState: ObservableObject {
    struct Message: Equatable {
        var text: String
        var detail = ""
        var symbol: String
        var tone = MiniPad.Tone.plain
        /// Volume, 0...1.
        var level: Double?
        /// How well the drawing fits so far, 0...1.
        var match: Double?

        static let waiting = Message(text: "Draw a shape", symbol: "hand.point.up.left")
        static let drawing = Message(text: "Drawing…", symbol: "scribble")
    }

    @Published var stroke: Stroke = []
    @Published var rest: Stroke = []
    @Published var message = Message.waiting
    @Published var padSize = Point(119, 80)
    @Published var strip: Double?
}

struct MiniPadContent: View {
    @ObservedObject var state: MiniPadState

    static let cornerRadius: CGFloat = 16
    private static let width: CGFloat = 210

    var body: some View {
        let message = state.message
        VStack(alignment: .leading, spacing: 8) {
            Pad(size: state.padSize, cornerRadius: 9) {
                if let strip = state.strip {
                    let isSliding = message.level != nil
                    Rectangle()
                        .fill(isSliding ? AnyShapeStyle(Color.accentColor.opacity(0.7)) : AnyShapeStyle(.quaternary))
                        .frame(width: max(Self.width * strip, 3))
                        .frame(maxWidth: .infinity, alignment: .trailing)
                }
                if state.rest.count > 1 {
                    DottedPath(stroke: state.rest, padSize: state.padSize)
                        .stroke(ink.opacity(0.55), style: StrokeStyle(lineWidth: 3, lineCap: .round, dash: [0.1, 7]))
                }
                if !state.stroke.isEmpty {
                    Ink(stroke: state.stroke, placement: .onPad(state.padSize), lineWidth: 5).fill(ink)
                }
            }
            .frame(width: Self.width)

            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Image(systemName: message.symbol).foregroundStyle(accent).frame(width: 16)
                VStack(alignment: .leading, spacing: 5) {
                    if let match = message.match {
                        HStack(alignment: .firstTextBaseline) {
                            Text(message.text).lineLimit(1)
                            Spacer(minLength: 6)
                            Text(match.formatted(.percent.precision(.fractionLength(0)))).monospacedDigit()
                        }
                        MatchBar(match: match, colour: ink).frame(height: 5)
                        Text(message.detail).font(.system(size: 11)).foregroundStyle(.secondary).lineLimit(1)
                    } else {
                        Text(message.text).lineLimit(2).fixedSize(horizontal: false, vertical: true)
                        if let level = message.level { LevelBar(level: level).frame(height: 5) }
                    }
                }
            }
            .font(.system(size: 12, weight: .medium))
            .foregroundStyle(message.tone == .plain && message.match == nil ? .secondary : .primary)
            // Always the same height, so the pad never jumps.
            .frame(width: Self.width, height: 46, alignment: .topLeading)
        }
        .padding(12)
        .fixedSize()
        .accessibilityHidden(true)
    }

    private var ink: Color {
        switch state.message.tone {
        case .plain: .accentColor
        case .understood: .green
        case .problem: .orange
        }
    }

    private var accent: AnyShapeStyle {
        state.message.tone == .plain ? AnyShapeStyle(.secondary) : AnyShapeStyle(ink)
    }
}

/// Where the drawing would go next.
private struct DottedPath: Shape {
    var stroke: Stroke
    var padSize: Point

    func path(in rect: CGRect) -> Path {
        let scale = rect.width / padSize.x
        return Path { path in
            path.addLines(stroke.map { CGPoint(x: rect.minX + $0.x * scale, y: rect.maxY - $0.y * scale) })
        }
    }
}

/// How close the drawing is, with a mark at the point where it counts.
private struct MatchBar: View {
    let match: Double
    let colour: Color

    var body: some View {
        GeometryReader { bar in
            Capsule().fill(.quaternary)
            Capsule().fill(colour).frame(width: bar.size.width * min(max(match, 0.03), 1))
            Rectangle().fill(.primary).frame(width: 1.5, height: bar.size.height + 4)
                .offset(x: bar.size.width * Recognizer.defaultThreshold, y: -2)
        }
    }
}
