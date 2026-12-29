import SwiftUI
import SquiggleCore

/// Draw it, check it isn't too like another gesture, then say what it does.
struct NewGesture: View {
    @ObservedObject var model: AppModel
    let onSave: (SavedGesture) -> Void
    let onCancel: () -> Void
    @ViewState private var name = ""
    @ViewState private var action = Action.openApp(path: "")

    var body: some View {
        Form {
            Section {
                if model.recordedStroke != nil {
                    TextField("Name", text: $name, prompt: Text(action.isComplete ? action.summary : "Optional"))
                    ActionEditor(model: model, action: $action)
                }
            } header: {
                VStack(spacing: 10) {
                    DrawingPad(model: model, finished: model.recordedStroke,
                               prompt: "Hold \(model.configuration.hotkey.name) and draw a shape on your trackpad with one finger")
                    status.frame(maxWidth: .infinity, minHeight: 24)
                }
                .padding(.bottom, 6)
                .detailHeader()
            }
        }
        .formStyle(.grouped)
        .safeAreaInset(edge: .bottom, spacing: 0) { buttons }
        .onAppear { model.startRecording(for: .newGesture) }
        // Once there is a drawing, let gestures fire again while the user fills in the rest.
        .onChange(of: model.recordedStroke) { if model.recordedStroke != nil { model.isRecording = false } }
        .onDisappear { model.stopRecording(for: .newGesture) }
    }

    @ViewBuilder private var status: some View {
        if let stroke = model.recordedStroke {
            VStack(spacing: 8) {
                if let problem = Feedback.problem(with: stroke, in: model) { FeedbackLine(feedback: problem) }
                Button("Draw again") { model.startRecording(for: .newGesture) }
            }
        } else {
            FeedbackLine(feedback: Feedback(tone: .plain, text: "Lift your finger when you’re done. Other gestures are off while you draw."))
        }
    }

    private var buttons: some View {
        HStack {
            Spacer()
            Button("Cancel", role: .cancel, action: onCancel).keyboardShortcut(.cancelAction)
            Button("Save", action: save).keyboardShortcut(.defaultAction).disabled(!canSave)
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 12)
        .background(Color(nsColor: .windowBackgroundColor))
        .overlay(alignment: .top) { Divider() }
    }

    private var canSave: Bool {
        guard let stroke = model.recordedStroke else { return false }
        return !Feedback.isTooSmall(stroke) && action.isComplete
    }

    private func save() {
        guard canSave, let stroke = model.recordedStroke else { return }
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        onSave(SavedGesture(name: trimmed.isEmpty ? action.summary : trimmed, examples: [stroke],
                            eitherDirection: false, action: action))
    }
}
