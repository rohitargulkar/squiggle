import SwiftUI
import SquiggleCore

/// The trackpad with ink on it. Saved shapes are black; whatever the user has just drawn is in the accent colour.
struct DrawingPad: View {
    @ObservedObject var live: LiveInk
    let padSize: Point
    let hotkey: Hotkey
    /// The saved shape, faint once there is fresh ink to compare it with.
    var saved: Stroke?
    /// The last finished drawing. The live one takes its place while a finger is down.
    var finished: Stroke?
    var prompt: String?

    static let width: CGFloat = 310

    init(model: AppModel, saved: Stroke? = nil, finished: Stroke? = nil, prompt: String? = nil) {
        live = model.liveInk
        padSize = model.padSize
        hotkey = model.configuration.hotkey
        self.saved = saved
        self.finished = finished
        self.prompt = prompt
    }

    var body: some View {
        let fresh = live.stroke.isEmpty ? finished : live.stroke
        Pad(size: padSize) {
            if let saved {
                Ink(stroke: saved, placement: .centred(padSize))
                    .fill(.primary)
                    .opacity(fresh == nil && prompt == nil ? 1 : 0.13)
            }
            if let fresh {
                Ink(stroke: fresh, placement: .onPad(padSize)).fill(Color.accentColor)
            } else if let prompt {
                PromptLabel(text: prompt, hotkey: hotkey)
            }
        }
        .frame(maxWidth: Self.width)
        .accessibilityDrawing()
        .accessibilityLabel("Trackpad")
        .accessibilityValue(description(fresh: fresh))
        .frame(maxWidth: .infinity)
    }

    private func description(fresh: Stroke?) -> String {
        if !live.stroke.isEmpty { return "Drawing" }
        if fresh != nil { return "Shows your drawing" }
        return prompt ?? "Shows the saved shape"
    }
}

private struct PromptLabel: View {
    let text: String
    let hotkey: Hotkey

    var body: some View {
        VStack(spacing: 12) {
            Text(hotkey.symbol)
                .font(.system(size: 22, weight: .medium))
                .frame(width: 46, height: 40)
                .background(.quaternary.opacity(0.7), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            Text(text)
                .font(.title3)
                .multilineTextAlignment(.center)
        }
        .padding(24)
    }
}
