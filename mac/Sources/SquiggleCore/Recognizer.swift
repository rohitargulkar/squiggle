import Foundation

/// Compares a drawn stroke with saved examples.
///
/// Both are reduced to the direction of travel at evenly spaced steps, and the score is the
/// average angle between them. An average angle, unlike a cosine, still counts the moderate
/// errors that separate a gentle curve from ">". Rotation is only forgiven up to a small
/// tilt, so "^" never reads as ">" and an L is not a "v".
public struct Recognizer: Sendable {
    public struct Match: Equatable, Sendable {
        public var id: UUID
        public var score: Double
    }

    public static let sampleCount = 48
    public static let maxTilt = 15.0 * .pi / 180
    /// Smaller drawings are treated as ordinary pointer movement.
    public static let minimumExtent = 14.0

    /// Lowest accepted score: 1 is identical, 0 is at right angles on average, and 0.89 is
    /// about 10 degrees off. Lower values start to accept wandering pointer movement.
    public var threshold: Double
    /// How far the best match must beat the runner-up. Too close to call means do nothing.
    public var margin: Double

    private struct Template: Sendable { var id: UUID; var shape: Shape }
    private var templates: [Template] = []
    /// The gesture that any scribble triggers. Scribbles never repeat exactly, so examples can't describe them.
    public var scribble: UUID?

    public static let defaultThreshold = 0.89

    public init(threshold: Double = defaultThreshold, margin: Double = 0.02) {
        self.threshold = threshold
        self.margin = margin
    }

    public mutating func add(id: UUID, examples: [Stroke], eitherDirection: Bool) {
        for example in examples where example.count > 1 {
            // Narrow, as drawn and wide, since people repeat a shape at different proportions.
            for stretch in [0.75, 1.0, 1.33] {
                let stroke = example.map { Point($0.x * stretch, $0.y) }
                templates.append(Template(id: id, shape: Shape(stroke)))
                if eitherDirection { templates.append(Template(id: id, shape: Shape(stroke.reversed()))) }
            }
        }
    }

    /// Best score per gesture, highest first, with no threshold applied.
    public func ranking(_ stroke: Stroke) -> [Match] {
        guard stroke.count > 1 else { return [] }
        let shape = Shape(stroke)
        var best: [UUID: Double] = [:]
        for template in templates {
            best[template.id] = max(best[template.id] ?? -1, template.shape.similarity(to: shape))
        }
        if let scribble { best[scribble] = stroke.isScribble ? 1 : 0 }
        return best.map { Match(id: $0.key, score: $0.value) }.sorted { $0.score > $1.score }
    }

    public func recognize(_ stroke: Stroke) -> Match? {
        guard stroke.extent >= Self.minimumExtent else { return nil }
        let ranked = ranking(stroke)
        guard let top = ranked.first, top.score >= threshold else { return nil }
        if ranked.count > 1, top.score - ranked[1].score < margin { return nil }
        return top
    }
}

struct Shape: Sendable {
    /// Direction of travel at each step, in radians.
    var headings: [Double]

    init(_ stroke: Stroke) {
        let points = stroke.resampled(to: Recognizer.sampleCount)
        // Measured across several samples so finger jitter doesn't dominate.
        headings = zip(points, points.dropFirst(5)).map { atan2($1.y - $0.y, $1.x - $0.x) }
    }

    func similarity(to other: Shape) -> Double {
        let turns = zip(headings, other.headings).lazy.map { $1 - $0 }
        let meanTurn = atan2(turns.reduce(0) { $0 + sin($1) }, turns.reduce(0) { $0 + cos($1) })
        let tilt = min(max(meanTurn, -Recognizer.maxTilt), Recognizer.maxTilt)
        var error = 0.0
        for i in headings.indices {
            // One step of slack, because corners never land at exactly the same point along the stroke.
            let nearby = max(i - 1, 0)...min(i + 1, headings.count - 1)
            error += nearby.lazy.map { abs(remainder(other.headings[i] - headings[$0] - tilt, 2 * .pi)) }.min()!
        }
        return 1 - error / Double(headings.count) / (.pi / 2)
    }
}
