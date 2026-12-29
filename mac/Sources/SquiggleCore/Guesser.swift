import Foundation

/// Says which gesture an unfinished drawing is heading for, by comparing it with the beginnings of saved ones.
public struct Guesser: Sendable {
    public struct Guess: Equatable, Sendable {
        public var id: UUID
        /// How closely the line so far follows the beginning of this gesture, on the recognizer's scale.
        public var score: Double
        /// Where the line would go from here to finish it, in millimetres. Empty when nothing is left.
        public var rest: Stroke
    }

    /// A gesture up to some point along the way.
    private struct Beginning: Sendable {
        var id: UUID
        var shape: Shape
        var length: Double
        var fullExtent: Double
        /// What comes after, measured from where the beginning ends.
        var rest: Stroke
    }

    /// Shorter lines could be the start of anything.
    public static let minimumExtent = 6.0
    /// About how big people draw. A beginning only suggests a size, so this settles how much is left.
    private static let usualExtent = 38.0

    private var beginnings: [Beginning] = []
    private var scribble: UUID?

    public init(_ gestures: [Gesture]) {
        for gesture in gestures {
            if gesture.isScribble { scribble = gesture.id; continue }
            for example in gesture.examples.suffix(4) where example.count > 1 {
                for stroke in gesture.eitherDirection ? [example, example.reversed()] : [example] {
                    add(stroke, id: gesture.id)
                }
            }
        }
    }

    private mutating func add(_ stroke: Stroke, id: UUID) {
        let points = stroke.resampled(to: 51), length = stroke.pathLength, extent = stroke.extent
        for last in stride(from: 6, through: 50, by: 4) {
            let end = points[last]
            beginnings.append(Beginning(id: id, shape: Shape(Array(points[...last])), length: length * Double(last) / 50, fullExtent: extent,
                                        rest: points[last...].map { Point($0.x - end.x, $0.y - end.y) }))
        }
    }

    /// Likeliest first, one per gesture. `current` is the guess on screen, which stays until another is clearly better.
    public func guesses(for stroke: Stroke, keeping current: UUID? = nil) -> [Guess] {
        guard stroke.extent >= Self.minimumExtent, let finger = stroke.last else { return [] }
        let shape = Shape(stroke), length = stroke.pathLength
        var best: [UUID: (guess: Guess, rank: Double)] = [:]
        for beginning in beginnings {
            let score = beginning.shape.similarity(to: shape), scale = length / beginning.length
            var rank = score - 0.05 * abs(log2(beginning.fullExtent * scale / Self.usualExtent))
            if beginning.id == current { rank += 0.02 }
            if rank > best[beginning.id]?.rank ?? -.infinity {
                let rest = beginning.rest.count > 1 ? beginning.rest.map { Point(finger.x + $0.x * scale, finger.y + $0.y * scale) } : []
                best[beginning.id] = (Guess(id: beginning.id, score: score, rest: rest), rank)
            }
        }
        // An N or a W also goes back and forth a few times, so until the fifth pass those can win.
        if let scribble, case let passes = stroke.scribblePasses, passes >= 3 {
            let score = passes >= 5 ? 1 : 0.62 + 0.06 * Double(passes)
            best[scribble] = (Guess(id: scribble, score: score, rest: []), score)
        }
        return best.values.sorted { $0.rank > $1.rank }.map(\.guess)
    }
}
