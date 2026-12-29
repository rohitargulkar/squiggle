import Foundation
import SquiggleCore

/// The drawing in progress, for views that follow the finger.
@MainActor
final class LiveInk: ObservableObject {
    @Published var stroke: Stroke = []
}

/// Everything the interface shows and changes. The app shell fills in the closures.
@MainActor
public final class AppModel: ObservableObject {
    public struct Attempt: Equatable {
        public var stroke: Stroke
        /// The gesture that fired, or nil when nothing matched well enough.
        public var gestureID: UUID?
        /// Best score seen, 0...1, even when nothing fired.
        public var score: Double
        public init(stroke: Stroke, gestureID: UUID?, score: Double) {
            self.stroke = stroke; self.gestureID = gestureID; self.score = score
        }
    }

    @Published public var configuration: Configuration { didSet { if configuration != oldValue { onConfigurationChange(configuration) } } }
    @Published public var isPaused = false
    /// The drawing in progress (hotkey held), in millimetres. Empty when nobody is drawing.
    public var liveStroke: Stroke {
        get { liveInk.stroke }
        set { if newValue != liveInk.stroke { liveInk.stroke = newValue } }
    }
    /// Kept apart because it changes with every touch, and only the pad needs to redraw for it.
    let liveInk = LiveInk()
    @Published public var lastAttempt: Attempt?
    /// While true, the next drawing lands in `recordedStroke` and fires nothing.
    @Published public var isRecording = false
    @Published public var recordedStroke: Stroke?
    /// What the drawing being recorded is for. Only the interface uses this.
    @Published var recordingPurpose: RecordingPurpose?
    /// Whether macOS lets Squiggle press keys. Only keystroke actions need it.
    @Published public var canSendKeys = false
    @Published public var opensAtLogin = false
    /// Physical trackpad size in millimetres.
    @Published public var padSize = Point(119, 80)

    public var onConfigurationChange: (Configuration) -> Void = { _ in }
    public var perform: (Action) -> Void = { _ in }
    public var requestKeyAccess: () -> Void = {}
    public var setOpensAtLogin: (Bool) -> Void = { _ in }
    /// Names from the Shortcuts app.
    public var loadShortcutNames: () async -> [String] = { [] }

    public init(configuration: Configuration) { self.configuration = configuration }

    /// An existing gesture that a new drawing could be confused with.
    public func lookalike(of stroke: Stroke, excluding id: UUID? = nil) -> Gesture? {
        guard let best = configuration.makeRecognizer(excluding: id).ranking(stroke).first, best.score > 0.84 else { return nil }
        return configuration.gestures.first { $0.id == best.id }
    }
}
