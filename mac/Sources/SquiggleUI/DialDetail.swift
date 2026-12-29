import SwiftUI
import SquiggleCore

struct DialDetail: View {
    @ObservedObject var model: AppModel

    /// Clockwise, as it is drawn to go forward.
    static let spiral: Stroke = (0...70).map { i in
        let t = Double(i) / 70, angle = (0.5 - 3.4 * t) * .pi
        return Point(60 + (13 + 9 * t) * cos(angle), 40 + (13 + 9 * t) * sin(angle))
    }

    var body: some View {
        Form {
            Section {
                Toggle(isOn: $model.configuration.isDialEnabled) {
                    Text("Move through videos by circling")
                    Text("Works in Chrome and Safari, in players that skip with the ← and → keys. YouTube moves 5 seconds for each quarter turn.")
                }
                if model.configuration.isDialEnabled { KeyAccessRow(model: model) }
            } header: {
                VStack(spacing: 10) {
                    DrawingPad(model: model, saved: Self.spiral)
                        .opacity(model.configuration.isDialEnabled ? 1 : 0.45)
                    FeedbackLine(feedback: Feedback(tone: .plain, text: hint)).frame(minHeight: 24)
                }
                .frame(maxWidth: .infinity)
                .padding(.bottom, 6)
                .detailHeader()
            }
        }
        .formStyle(.grouped)
    }

    private var hint: String {
        model.configuration.isDialEnabled
            ? "Hold \(model.configuration.hotkey.name) and keep circling. Clockwise goes forward, the other way goes back."
            : "Turn this on to move through videos by circling."
    }
}
