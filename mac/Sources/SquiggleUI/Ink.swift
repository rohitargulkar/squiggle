import SwiftUI
import SquiggleCore

/// A stroke drawn as pen ink: smooth, round-ended, thinning towards the finish,
/// with a dot where the finger started.
struct Ink: Shape {
    enum Placement: Equatable, Sendable {
        /// Fills the frame, whatever size it was drawn at.
        case fit
        /// Where and how big it was drawn on a trackpad of this size.
        case onPad(Point)
        /// Real size, but centred on the trackpad.
        case centred(Point)
    }

    var stroke: Stroke
    var placement: Placement = .fit
    var lineWidth: CGFloat = 7
    /// How much of the stroke is drawn, for the draw-on animation.
    var progress = 1.0

    var animatableData: Double {
        get { progress }
        set { progress = newValue }
    }

    private var dotRadius: CGFloat { lineWidth * 0.92 }

    func path(in rect: CGRect) -> Path {
        var path = Path()
        guard let start = stroke.first, progress > 0 else { return path }
        let transform = transform(in: rect)
        path.addDisc(at: transform(start), radius: dotRadius)

        let points = Self.smoothed(stroke).map(transform)
        guard points.count > 1 else { return path }
        let last = Double(points.count - 1)
        let end = min(progress, 1) * last

        for i in 0..<(points.count - 1) where Double(i) < end {
            let part = min(end - Double(i), 1)
            let a = points[i], next = points[i + 1]
            let b = CGPoint(x: a.x + (next.x - a.x) * part, y: a.y + (next.y - a.y) * part)
            let ra = radius(at: Double(i) / last), rb = radius(at: (Double(i) + part) / last)
            path.addBand(from: a, radius: ra, to: b, radius: rb)
            path.addDisc(at: b, radius: rb)
        }
        return path
    }

    private func radius(at t: Double) -> CGFloat {
        let ease = t * t * (3 - 2 * t)
        return lineWidth / 2 * (1 - 0.55 * ease)
    }

    /// Millimetres with y up, to points with y down.
    private func transform(in rect: CGRect) -> (Point) -> CGPoint {
        let box = stroke.bounds
        let middle = Point(box.minX + box.width / 2, box.minY + box.height / 2)
        let scale: Double
        let origin: Point
        switch placement {
        case .fit:
            let room = rect.insetBy(dx: dotRadius, dy: dotRadius)
            scale = min(max(room.width, 1) / max(box.width, 0.01), max(room.height, 1) / max(box.height, 0.01))
            origin = middle
        case .onPad(let pad):
            scale = rect.width / pad.x
            origin = Point(pad.x / 2, pad.y / 2)
        case .centred(let pad):
            scale = rect.width / pad.x
            origin = middle
        }
        return { CGPoint(x: rect.midX + ($0.x - origin.x) * scale, y: rect.midY - ($0.y - origin.y) * scale) }
    }

    /// Evens out sensor jitter and softens corners slightly, keeping both ends where they were.
    static func smoothed(_ stroke: Stroke) -> Stroke {
        guard stroke.count > 1 else { return stroke }
        var points = stroke.resampled(to: min(max(Int(stroke.pathLength), 32), 160))
        for _ in 0..<4 {
            let old = points
            for i in 1..<(old.count - 1) {
                points[i] = Point((old[i - 1].x + 2 * old[i].x + old[i + 1].x) / 4,
                                  (old[i - 1].y + 2 * old[i].y + old[i + 1].y) / 4)
            }
        }
        return points
    }
}

/// Every piece winds the same way, so overlaps fill solidly instead of cutting holes.
private extension Path {
    mutating func addDisc(at centre: CGPoint, radius: CGFloat) {
        move(to: CGPoint(x: centre.x + radius, y: centre.y))
        addArc(center: centre, radius: radius, startAngle: .zero, endAngle: .degrees(360), clockwise: false)
        closeSubpath()
    }

    mutating func addBand(from a: CGPoint, radius ra: CGFloat, to b: CGPoint, radius rb: CGFloat) {
        let length = hypot(b.x - a.x, b.y - a.y)
        guard length > 0 else { return }
        let nx = -(b.y - a.y) / length, ny = (b.x - a.x) / length
        move(to: CGPoint(x: a.x - nx * ra, y: a.y - ny * ra))
        addLine(to: CGPoint(x: b.x - nx * rb, y: b.y - ny * rb))
        addLine(to: CGPoint(x: b.x + nx * rb, y: b.y + ny * rb))
        addLine(to: CGPoint(x: a.x + nx * ra, y: a.y + ny * ra))
        closeSubpath()
    }
}

extension SquiggleCore.Gesture {
    /// The example that best stands for the gesture. Starter shapes come in narrow, regular
    /// and wide versions, so theirs is the second.
    var portrait: Stroke {
        eitherDirection && examples.count >= 3 ? examples[1] : examples.first ?? []
    }

    var displayName: String {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        return trimmed.isEmpty ? action.summary : trimmed
    }
}
