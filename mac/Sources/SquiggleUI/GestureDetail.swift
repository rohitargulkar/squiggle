import SwiftUI
import SquiggleCore

struct GestureDetail: View {
    @ObservedObject var model: AppModel
    @Binding var gesture: SavedGesture
    let onDelete: () -> Void
    @ViewState private var attempt: AppModel.Attempt?

    var body: some View {
        Form {
            Section {
                TextField("Name", text: $gesture.name, prompt: Text(gesture.action.summary))
                Toggle("Turned on", isOn: $gesture.enabled)
            } header: {
                VStack(spacing: 10) {
                    DrawingPad(model: model, saved: gesture.portrait, finished: finished,
                               prompt: isWaiting ? "Hold \(model.configuration.hotkey.name) and draw “\(gesture.displayName)” again" : nil)
                    status.frame(maxWidth: .infinity, minHeight: 24)
                }
                .padding(.bottom, 6)
                .detailHeader()
            }
            Section {
                ActionEditor(model: model, action: $gesture.action)
            }
            AppActionsSection(model: model, gesture: $gesture)
            Section {
                if gesture.isScribble {
                    Text("Any quick back-and-forth works, in any direction, as long as you cross at least five times.")
                        .foregroundStyle(.secondary)
                } else {
                    ExamplesRow(gesture: $gesture, isAdding: isAdding) { model.startRecording(for: purpose) }
                }
            } footer: {
                HStack {
                    Spacer()
                    Button("Delete gesture…", action: onDelete)
                }
                .padding(.top, 8)
            }
        }
        .formStyle(.grouped)
        .onChange(of: model.lastAttempt) { attempt = model.lastAttempt }
        .onChange(of: model.recordedStroke) { if isAdding, let stroke = model.recordedStroke { receive(stroke) } }
        .onDisappear { model.stopRecording(for: purpose) }
    }

    // MARK: Adding an example

    private var purpose: RecordingPurpose { .example(of: gesture.id) }
    private var isAdding: Bool { model.recordingPurpose == purpose }
    private var isWaiting: Bool { isAdding && model.recordedStroke == nil }
    private var finished: Stroke? { isAdding ? model.recordedStroke : attempt?.stroke }

    private func receive(_ stroke: Stroke) {
        if Feedback.problem(with: stroke, excluding: gesture.id, in: model) == nil {
            save(stroke)
        } else {
            model.isRecording = false
        }
    }

    private func save(_ stroke: Stroke) {
        gesture.examples.append(stroke)
        attempt = nil
        model.stopRecording()
    }

    // MARK: The line under the pad

    @ViewBuilder private var status: some View {
        if isAdding {
            if let stroke = model.recordedStroke, let problem = Feedback.problem(with: stroke, excluding: gesture.id, in: model) {
                VStack(spacing: 8) {
                    FeedbackLine(feedback: problem)
                    HStack {
                        Button("Cancel") { model.stopRecording() }
                        if !Feedback.isTooSmall(stroke) { Button("Add anyway") { save(stroke) } }
                        Button("Draw again") { model.startRecording(for: purpose) }
                    }
                }
            } else {
                Button("Cancel") { model.stopRecording() }
            }
        } else if model.isPaused {
            HStack {
                FeedbackLine(feedback: Feedback(tone: .plain, text: "Squiggle is paused, so drawing does nothing."))
                Button("Resume") { model.isPaused = false }
            }
        } else if let attempt {
            FeedbackLine(feedback: .attempt(attempt, practising: gesture, in: model))
        } else if !gesture.enabled {
            FeedbackLine(feedback: Feedback(tone: .plain, text: "Turn this gesture on to use it."))
        } else {
            FeedbackLine(feedback: Feedback(tone: .plain, text: hint))
        }
    }

    private var hint: String {
        if gesture.isScribble { return "Hold \(model.configuration.hotkey.name) and scribble back and forth to practise." }
        return gesture.eitherDirection
            ? "Hold \(model.configuration.hotkey.name) and draw this to practise. Start from either end."
            : "Hold \(model.configuration.hotkey.name) and draw this to practise. Start from the dot."
    }
}

/// The drawings a gesture is compared with. More of them make it more forgiving.
private struct ExamplesRow: View {
    @Binding var gesture: SavedGesture
    let isAdding: Bool
    let onAdd: () -> Void

    var body: some View {
        LabeledContent {
            Button("Add another example", action: onAdd).disabled(isAdding)
        } label: {
            Text(gesture.examples.count == 1 ? "1 example" : "\(gesture.examples.count) examples")
            Text("Draw it a few different ways and Squiggle recognises it more easily.")
        }
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                ForEach(Array(gesture.examples.enumerated()), id: \.offset) { index, example in
                    ExampleThumbnail(stroke: example, label: "Example \(index + 1)",
                                     onRemove: gesture.examples.count > 1 ? { gesture.examples.remove(at: index) } : nil)
                }
            }
            .padding(.vertical, 6)
        }
        .scrollIndicators(.never)
    }
}

private struct ExampleThumbnail: View {
    let stroke: Stroke
    let label: String
    let onRemove: (() -> Void)?
    @ViewState private var isHovering = false

    var body: some View {
        PadThumbnail(content: .stroke(stroke), width: 56)
            .overlay(alignment: .topTrailing) {
                if isHovering, let onRemove {
                    Button(action: onRemove) {
                        Image(systemName: "xmark.circle.fill")
                            .symbolRenderingMode(.palette)
                            .foregroundStyle(.white, .gray)
                    }
                    .buttonStyle(.plain)
                    .offset(x: 5, y: -5)
                    .help("Remove this example")
                }
            }
            .onHover { isHovering = $0 }
            .contextMenu { if let onRemove { Button("Remove example", action: onRemove) } }
            .accessibilityDrawing()
            .accessibilityHidden(false)
            .accessibilityLabel(label)
            .accessibilityActions { if let onRemove { Button("Remove", action: onRemove) } }
    }
}

extension View {
    /// Form headers are styled as small bold captions; this puts body text back.
    func detailHeader() -> some View {
        font(.body).fontWeight(.regular).foregroundStyle(.primary).textCase(nil)
    }
}
