import SwiftUI
import SquiggleCore

struct EdgeDetail: View {
    @ObservedObject var model: AppModel

    var body: some View {
        let edge = model.configuration.edge
        Form {
            Section {
                Toggle("Change the volume from the edge", isOn: $model.configuration.edge.enabled)
                Toggle(isOn: $model.configuration.edge.needsHotkey) {
                    Text("Only while holding \(model.configuration.hotkey.name)")
                    Text("Keeps the volume still when you move the pointer near the edge.")
                }
                .disabled(!edge.enabled)
                LabeledContent("Strip width") {
                    HStack {
                        Slider(value: $model.configuration.edge.width, in: 2...15) { Text("Strip width") }
                            .labelsHidden()
                            .frame(width: 190)
                            .accessibilityValue("\(Int(edge.width.rounded())) millimetres")
                        Text("\(Int(edge.width.rounded())) mm").valueLabel()
                    }
                }
                .disabled(!edge.enabled)
                LabeledContent {
                    HStack {
                        Slider(value: $model.configuration.edge.sensitivity, in: 0.25...2) { Text("Sensitivity") }
                            .labelsHidden()
                            .frame(width: 190)
                            .accessibilityValue(change)
                        Text(change).valueLabel()
                    }
                } label: {
                    Text("Sensitivity")
                    Text("How much a slide from bottom to top changes the volume.")
                }
                .disabled(!edge.enabled)
            } header: {
                VStack(spacing: 10) {
                    Pad(size: model.padSize) { EdgeStrip(fraction: edge.width / model.padSize.x, isOn: edge.enabled) }
                        .frame(maxWidth: DrawingPad.width)
                        .accessibilityDrawing()
                        .accessibilityLabel("Trackpad with a \(Int(edge.width.rounded())) millimetre strip on the right edge")
                    FeedbackLine(feedback: Feedback(tone: .plain, text: hint)).frame(minHeight: 24)
                }
                .frame(maxWidth: .infinity)
                .padding(.bottom, 6)
                .detailHeader()
            }
        }
        .formStyle(.grouped)
    }

    private var change: String {
        model.configuration.edge.sensitivity.formatted(.percent.precision(.fractionLength(0)))
    }

    private var hint: String {
        let edge = model.configuration.edge
        guard edge.enabled else { return "Turn this on to change the volume by sliding along the right edge." }
        let hotkey = model.configuration.hotkey.name
        return edge.needsHotkey
            ? "Hold \(hotkey) and slide one finger up or down the right edge."
            : "Slide one finger up or down the right edge, with or without \(hotkey)."
    }
}

private struct EdgeStrip: View {
    let fraction: Double
    let isOn: Bool

    var body: some View {
        GeometryReader { pad in
            let width = pad.size.width * fraction
            Rectangle()
                .fill(isOn ? AnyShapeStyle(Color.accentColor.opacity(0.22)) : AnyShapeStyle(.quaternary.opacity(0.5)))
                .overlay(alignment: .leading) {
                    Rectangle().fill(isOn ? AnyShapeStyle(Color.accentColor) : AnyShapeStyle(.tertiary)).frame(width: 1)
                }
                .overlay {
                    VStack {
                        Image(systemName: "chevron.up")
                        Spacer()
                        Circle().frame(width: min(width * 0.6, 16))
                        Spacer()
                        Image(systemName: "chevron.down")
                    }
                    .font(.system(size: min(width * 0.45, 12), weight: .bold))
                    .foregroundStyle(isOn ? AnyShapeStyle(Color.accentColor) : AnyShapeStyle(.tertiary))
                    .padding(.vertical, 14)
                }
                .frame(width: width)
                .frame(maxWidth: .infinity, alignment: .trailing)
        }
    }
}

private extension Text {
    func valueLabel() -> some View {
        monospacedDigit().foregroundStyle(.secondary).frame(width: 46, alignment: .trailing)
    }
}
