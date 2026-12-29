import Foundation

/// Notices when someone draws the same unknown shape three times in a row, which saves it as a new gesture.
public struct ShapeLearner: Sendable {
    public enum Progress: Equatable, Sendable {
        case nothing
        /// Drawn twice. Once more saves it.
        case onceMore
        case learned([Stroke])
    }

    /// Longest gap between two drawings of the shape, in seconds.
    static let patience = 6.0
    private var drawings: [Stroke] = []
    private var lastTime = -Double.infinity

    public init() {}

    /// Call with every drawing that matched nothing. `closest` is its best score against saved gestures.
    public mutating func offer(_ stroke: Stroke, closest: Double, time: Double) -> Progress {
        // A near miss is someone retrying a gesture they already have.
        guard Self.isDeliberate(stroke), closest < 0.85 else { return .nothing }
        // The drawings must also be more like each other than like anything saved.
        if time - lastTime > Self.patience || similarity(to: stroke) < max(0.86, closest + 0.03) { drawings = [] }
        lastTime = time
        drawings.append(stroke)
        guard drawings.count >= 3 else { return drawings.count == 2 ? .onceMore : .nothing }
        defer { drawings = [] }
        return .learned(drawings)
    }

    /// Big and bent enough not to be ordinary pointer movement.
    static func isDeliberate(_ stroke: Stroke) -> Bool {
        stroke.extent >= 20 && !stroke.isStraight && stroke.totalTurning >= 75 * .pi / 180
    }

    private func similarity(to stroke: Stroke) -> Double {
        var recognizer = Recognizer()
        recognizer.add(id: UUID(), examples: drawings, eitherDirection: false)
        return recognizer.ranking(stroke).first?.score ?? 0
    }
}
