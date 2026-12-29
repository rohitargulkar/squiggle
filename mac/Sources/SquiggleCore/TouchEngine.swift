import Foundation

public struct Touch: Sendable {
    public var id: Int
    public var position: Point
    public init(id: Int, position: Point) { self.id = id; self.position = position }
}

public enum HotkeyState: Sendable {
    case up
    /// The hotkey is down on its own and nothing else has happened since.
    case armed
    /// The hotkey is down but already used for something, such as a shortcut or a click.
    case spent
}

public struct EdgeSettings: Codable, Equatable, Sendable {
    public var enabled = true
    /// Width of the strip along the right edge, in millimetres.
    public var width = 12.0
    /// Volume change for a slide covering the full height of the trackpad.
    public var sensitivity = 1.0
    /// Whether the hotkey has to be held, so that ordinary pointer movement by the edge does nothing.
    public var needsHotkey = true
    public init() {}
}

extension EdgeSettings {
    private enum CodingKeys: String, CodingKey {
        case enabled, width, sensitivity
        case needsHotkey = "needsCommand"
    }

    /// Files saved by earlier versions lack the newer settings.
    public init(from decoder: Decoder) throws {
        let saved = try decoder.container(keyedBy: CodingKeys.self)
        self.init()
        enabled = try saved.decode(Bool.self, forKey: .enabled)
        width = try saved.decode(Double.self, forKey: .width)
        sensitivity = try saved.decode(Double.self, forKey: .sensitivity)
        needsHotkey = try saved.decodeIfPresent(Bool.self, forKey: .needsHotkey) ?? true
    }
}

/// Turns raw touches into drawings and edge slides. No system calls, so it can be tested directly.
public struct TouchEngine: Sendable {
    public enum Event: Equatable, Sendable {
        case strokeMoved(Stroke)
        case strokeFinished(Stroke)
        case strokeCancelled
        /// The finger is resting at the end of a drawing. Call `beginHold` to keep it until the finger lifts.
        case strokeHeld(Stroke)
        case holdEnded
        case dialBegan
        /// Turns since the last event, clockwise is positive.
        case dialTurned(Double)
        case dialEnded
        case edgeTouched
        case edgeBegan
        /// Fraction of the trackpad's height moved since the last event, positive is up.
        case edgeMoved(Double)
        /// The finger left the strip's control: a slide finished, or it never became one.
        case edgeEnded
    }

    private enum State {
        case idle
        case drawing(Drawing)
        case holding(id: Int)
        case dialing(id: Int, TurnMeter)
        /// Down in the strip, but not yet clear whether it is a slide or something else.
        case edgeCandidate(id: Int, path: Stroke)
        case edgeSliding(id: Int, lastY: Double)
        /// Ignore everything until all fingers lift.
        case ignoring
    }

    private struct Drawing {
        var id: Int
        var stroke: Stroke
        var restPoint: Point
        var restingSince: Double
        var isHeld = false
        var turns: TurnMeter

        init(id: Int, stroke: Stroke, time: Double) {
            self.id = id; self.stroke = stroke
            restPoint = stroke[stroke.count - 1]; restingSince = time
            turns = TurnMeter(at: restPoint)
        }
    }

    /// A finger that stays within this many millimetres is resting.
    static let restRadius = 1.2
    /// A stop this long starts a new drawing, so two pointer moves in a row aren't read as one shape.
    public static let pauseTime = 0.25
    public static let holdTime = 0.4
    /// More than one circle, so that a single circle can still be a gesture.
    static let dialStart = 1.25
    static let slideStart = 4.0
    static let sidewaysLimit = 4.0

    public var padSize: Point
    public var edge: EdgeSettings
    /// Whether circling turns a drawing into a dial.
    public var isDialEnabled = false
    private var state = State.idle
    private var previousIDs: Set<Int> = []

    public init(padSize: Point, edge: EdgeSettings = EdgeSettings()) {
        self.padSize = padSize
        self.edge = edge
    }

    private func edgeAccepts(_ hotkey: HotkeyState) -> Bool { hotkey != .up || !edge.needsHotkey }

    /// Keeps a held drawing going until the finger lifts, whatever happens to the hotkey meanwhile.
    public mutating func beginHold() {
        if case .drawing(let drawing) = state { state = .holding(id: drawing.id) }
    }

    /// `time` is in seconds, from any starting point.
    public mutating func process(_ touches: [Touch], hotkey: HotkeyState, isTyping: Bool = false, time: Double = 0) -> [Event] {
        defer { previousIDs = Set(touches.map(\.id)) }

        if case .holding(let id) = state {
            if touches.contains(where: { $0.id == id }) { return [] }
            state = touches.isEmpty ? .idle : .ignoring
            return [.holdEnded]
        }

        if case .dialing(let id, var turns) = state {
            guard touches.count == 1, touches[0].id == id else {
                state = touches.isEmpty ? .idle : .ignoring
                return [.dialEnded]
            }
            let turned = turns.move(to: touches[0].position)
            state = .dialing(id: id, turns)
            return turned == 0 ? [] : [.dialTurned(turned)]
        }

        if case .drawing(var drawing) = state {
            if hotkey == .spent || touches.count > 1 {
                state = touches.count > 1 ? .ignoring : .idle
                return [.strokeCancelled]
            }
            guard hotkey == .armed, let touch = touches.first, touch.id == drawing.id else {
                state = .idle
                return [.strokeFinished(drawing.stroke)]
            }
            defer { if case .drawing = state { state = .drawing(drawing) } }
            let position = touch.position
            if position.distance(to: drawing.restPoint) < Self.restRadius {
                if !drawing.isHeld, time - drawing.restingSince >= Self.holdTime, drawing.stroke.extent >= Recognizer.minimumExtent {
                    drawing.isHeld = true
                    return [.strokeHeld(drawing.stroke)]
                }
            } else {
                if time - drawing.restingSince >= Self.pauseTime {
                    drawing = Drawing(id: drawing.id, stroke: [drawing.restPoint], time: time)
                }
                drawing.restPoint = position
                drawing.restingSince = time
            }
            // Skip sub-half-millimetre jitter from a resting finger.
            guard drawing.stroke[drawing.stroke.count - 1].distance(to: position) >= 0.5 else { return [] }
            drawing.stroke.append(position)
            _ = drawing.turns.move(to: position)
            if isDialEnabled, abs(drawing.turns.total) >= Self.dialStart, drawing.turns.isRound {
                state = .dialing(id: drawing.id, drawing.turns)
                return [.dialBegan]
            }
            return [.strokeMoved(drawing.stroke)]
        }

        if case .edgeSliding(let id, let lastY) = state {
            guard touches.count == 1, touches[0].id == id else {
                state = touches.isEmpty ? .idle : .ignoring
                return [.edgeEnded]
            }
            let y = touches[0].position.y
            guard y != lastY else { return [] }
            state = .edgeSliding(id: id, lastY: y)
            return [.edgeMoved((y - lastY) / padSize.y)]
        }

        if case .edgeCandidate(let id, let path) = state {
            guard touches.count == 1, let touch = touches.first, touch.id == id else {
                state = touches.isEmpty ? .idle : .ignoring
                return [.edgeEnded]
            }
            guard edgeAccepts(hotkey) else { state = .idle; return [.edgeEnded] }
            let dx = abs(touch.position.x - path[0].x), dy = abs(touch.position.y - path[0].y)
            // A straight up or down start is a slide even with the hotkey held, since every other gesture needs it.
            if dy >= Self.slideStart, dy > dx * 2 {
                state = .edgeSliding(id: id, lastY: touch.position.y)
                return [.edgeBegan]
            }
            let path = path + [touch.position]
            guard dx > Self.sidewaysLimit else {
                state = .edgeCandidate(id: id, path: path)
                return []
            }
            // Drawings can start in the strip too, so nothing drawn so far is lost.
            guard hotkey == .armed else { state = .idle; return [.edgeEnded] }
            state = .drawing(Drawing(id: id, stroke: path, time: time))
            return [.strokeMoved(path)]
        }

        guard let touch = touches.first else { state = .idle; return [] }
        guard touches.count == 1 else { state = .ignoring; return [] }

        if case .ignoring = state { return [] }
        // Without the hotkey to go by, only a finger that lands in the strip counts. With it, the finger may be there first.
        if edge.enabled, !isTyping, edgeAccepts(hotkey), edge.needsHotkey || !previousIDs.contains(touch.id),
           touch.position.x >= padSize.x - edge.width {
            state = .edgeCandidate(id: touch.id, path: [touch.position])
            return [.edgeTouched]
        }
        if hotkey == .armed {
            state = .drawing(Drawing(id: touch.id, stroke: [touch.position], time: time))
            return []
        }
        return []
    }
}

/// Follows how far a finger has gone round, clockwise positive, whatever the size of the circles.
struct TurnMeter: Sendable {
    /// Turns since the last sharp corner.
    private(set) var total = 0.0
    private var anchor: Point
    private var heading: Double?
    private var trail: [(point: Point, total: Double)] = []

    init(at point: Point) { anchor = point }

    /// Returns the turns added by this move.
    mutating func move(to point: Point) -> Double {
        // Directions between closer points are mostly jitter.
        guard anchor.distance(to: point) >= 2 else { return 0 }
        let new = atan2(point.y - anchor.y, point.x - anchor.x)
        defer { anchor = point; heading = new }
        guard let heading else { return 0 }
        let change = -remainder(new - heading, 2 * .pi) / (2 * .pi)
        // A circle never turns this sharply in 2 mm. A scribble does at each end.
        guard abs(change) < 0.28 else { total = 0; trail = []; return 0 }
        total += change
        trail.append((point, total))
        return change
    }

    /// Whether the last full turn was a circle rather than a flattened loop.
    var isRound: Bool {
        let bounds = trail.filter { abs($0.total - total) <= 1 }.map(\.point).bounds
        return min(bounds.width, bounds.height) >= max(6, 0.45 * max(bounds.width, bounds.height))
    }
}
