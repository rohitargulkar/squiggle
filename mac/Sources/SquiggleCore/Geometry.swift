import Foundation

/// A finger position in millimetres, origin at the trackpad's bottom-left corner.
public struct Point: Codable, Equatable, Sendable {
    public var x, y: Double
    public init(_ x: Double, _ y: Double) { self.x = x; self.y = y }

    public func distance(to other: Point) -> Double { hypot(x - other.x, y - other.y) }
}

public typealias Stroke = [Point]

public extension Array where Element == Point {
    var pathLength: Double { zip(self, dropFirst()).reduce(0) { $0 + $1.0.distance(to: $1.1) } }

    var bounds: (minX: Double, minY: Double, width: Double, height: Double) {
        guard let first else { return (0, 0, 0, 0) }
        var (x0, x1, y0, y1) = (first.x, first.x, first.y, first.y)
        for p in self {
            x0 = Swift.min(x0, p.x); x1 = Swift.max(x1, p.x)
            y0 = Swift.min(y0, p.y); y1 = Swift.max(y1, p.y)
        }
        return (x0, y0, x1 - x0, y1 - y0)
    }

    /// Diagonal of the bounding box.
    var extent: Double { hypot(bounds.width, bounds.height) }

    var isStraight: Bool {
        guard let first, let last else { return false }
        return first.distance(to: last) > 0.95 * pathLength
    }

    /// Whether this goes quickly back and forth at least five times along one line. A W has four
    /// legs and a Z has three, so neither counts, and it is hard to do by accident.
    var isScribble: Bool { scribblePasses >= 5 }

    /// How many times this has gone back and forth along one line, or 0 if it isn't doing that.
    var scribblePasses: Int {
        guard extent >= 12, pathLength >= 2 * extent else { return 0 }
        let points = resampled(to: Swift.min(Swift.max(Int(pathLength / 1.5), 24), 400))
        let steps = zip(points, points.dropFirst()).map { Point($1.x - $0.x, $1.y - $0.y) }
        // Doubling each angle makes opposite directions agree. They cancel out for circles.
        let doubled = steps.map { 2 * atan2($0.y, $0.x) }, n = Double(steps.count)
        let c = doubled.reduce(0) { $0 + cos($1) } / n, s = doubled.reduce(0) { $0 + sin($1) } / n
        guard hypot(c, s) >= 0.55 else { return 0 }
        let axis = atan2(s, c) / 2

        var legs = 1, direction = 0.0, turningPoint = 0.0, along = 0.0
        for step in steps {
            along += step.x * cos(axis) + step.y * sin(axis)
            if direction == 0 {
                if abs(along) >= 5 { direction = along > 0 ? 1 : -1; turningPoint = along }
            } else if (along - turningPoint) * direction > 0 {
                turningPoint = along
            } else if abs(along - turningPoint) >= 5 {
                direction = -direction; turningPoint = along; legs += 1
            }
        }
        return legs
    }

    /// Total change of direction in radians, however it is shared between left and right.
    var totalTurning: Double {
        let points = resampled(to: 16)
        let headings = zip(points, points.dropFirst()).map { atan2($1.y - $0.y, $1.x - $0.x) }
        return zip(headings, headings.dropFirst()).reduce(0) { $0 + abs(remainder($1.1 - $1.0, 2 * .pi)) }
    }

    /// `count` points evenly spaced along the path.
    func resampled(to count: Int) -> [Point] {
        let total = pathLength
        guard self.count > 1, total > 0 else { return Array(repeating: first ?? Point(0, 0), count: count) }
        let step = total / Double(count - 1)
        var result = [self[0]], travelled = 0.0, target = step
        for (a, b) in zip(self, dropFirst()) {
            let length = a.distance(to: b)
            while length > 0, travelled + length >= target, result.count < count - 1 {
                let t = (target - travelled) / length
                result.append(Point(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t))
                target += step
            }
            travelled += length
        }
        while result.count < count { result.append(self[self.count - 1]) }
        return result
    }
}
