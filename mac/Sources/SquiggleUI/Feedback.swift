import SwiftUI
import SquiggleCore

/// One line about a drawing: what it matched, or what's wrong with it.
struct Feedback: Equatable {
    enum Tone { case plain, good, warning }

    var tone: Tone
    var text: String

    /// What happened to a practice drawing, from the point of view of the gesture on screen.
    @MainActor
    static func attempt(_ attempt: AppModel.Attempt, practising gesture: SavedGesture, in model: AppModel) -> Feedback {
        let percent = attempt.score.formatted(.percent.precision(.fractionLength(0)))
        if attempt.gestureID == gesture.id {
            return Feedback(tone: .good, text: "That’s “\(gesture.displayName)”, a \(percent) match.")
        }
        if let other = model.configuration.gestures.first(where: { $0.id == attempt.gestureID }) {
            return Feedback(tone: .warning, text: "That matched “\(other.displayName)” instead.")
        }
        if attempt.stroke.extent < Recognizer.minimumExtent {
            return Feedback(tone: .warning, text: "Too small to read. Draw it a bit bigger.")
        }
        let recognizer = model.configuration.makeRecognizer()
        let closest = recognizer.ranking(attempt.stroke).prefix(2).compactMap { match in
            model.configuration.gestures.first { $0.id == match.id }?.displayName
        }
        if attempt.score >= recognizer.threshold, closest.count == 2 {
            return Feedback(tone: .warning, text: "Too close to call between “\(closest[0])” and “\(closest[1])”.")
        }
        guard let name = closest.first else { return Feedback(tone: .warning, text: "No match.") }
        let needed = recognizer.threshold.formatted(.percent.precision(.fractionLength(0)))
        return Feedback(tone: .warning, text: "No match. Closest was “\(name)” at \(percent), and it takes \(needed).")
    }

    /// Why a new drawing might not work well, or nil if it's fine.
    @MainActor
    static func problem(with stroke: Stroke, excluding id: UUID? = nil, in model: AppModel) -> Feedback? {
        if isTooSmall(stroke) {
            return Feedback(tone: .warning, text: "Too small to recognise later. Draw it at least 2 cm across.")
        }
        if let other = model.lookalike(of: stroke, excluding: id) {
            return Feedback(tone: .warning, text: "This looks a lot like “\(other.displayName)”, so Squiggle may mix them up.")
        }
        if isStraight(stroke) {
            return Feedback(tone: .warning, text: "A straight line can also go off when you move the pointer with \(model.configuration.hotkey.symbol) held. A shape with a bend is safer.")
        }
        return nil
    }

    private static func isStraight(_ stroke: Stroke) -> Bool {
        guard let first = stroke.first, let last = stroke.last else { return false }
        return first.distance(to: last) > 0.95 * stroke.pathLength
    }

    static func isTooSmall(_ stroke: Stroke) -> Bool { stroke.extent < Recognizer.minimumExtent }
}

struct FeedbackLine: View {
    let feedback: Feedback

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            switch feedback.tone {
            case .plain: EmptyView()
            case .good: Image(systemName: "checkmark.circle.fill").foregroundStyle(.green)
            case .warning: Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
            }
            Text(feedback.text)
                .foregroundStyle(feedback.tone == .plain ? .secondary : .primary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .font(.callout)
        .multilineTextAlignment(.center)
        .accessibilityElement(children: .combine)
    }
}
