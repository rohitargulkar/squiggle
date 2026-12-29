import SwiftUI
import SquiggleCore

@MainActor
final class HUDState: ObservableObject {
    struct Message: Equatable {
        var title = ""
        var symbol = ""
        var stroke: Stroke?
        var level: Double?
        var failed = false
    }

    @Published var message = Message()
    /// Changes with every new drawing so that its ink is drawn on again.
    @Published var drawing = 0
}

struct HUDContent: View {
    @ObservedObject var state: HUDState

    static let cornerRadius: CGFloat = 18
    private static let barWidth: CGFloat = 150

    var body: some View {
        let message = state.message
        HStack(spacing: 14) {
            if let stroke = message.stroke {
                DrawnOnInk(stroke: stroke, failed: message.failed)
                    .frame(width: 44, height: 40)
                    .id(state.drawing)
            }
            VStack(alignment: .leading, spacing: 7) {
                HStack(spacing: 7) {
                    Image(systemName: message.symbol)
                        .foregroundStyle(message.failed ? AnyShapeStyle(.orange) : AnyShapeStyle(.secondary))
                        // Speaker symbols differ in width, which would make the title jump about.
                        .frame(minWidth: 20)
                    Text(message.title).lineLimit(2).frame(idealWidth: message.title.count > 36 ? 270 : nil, alignment: .leading)
                        .fixedSize()
                }
                .font(.system(size: 14, weight: .medium))
                if let level = message.level {
                    LevelBar(level: level).frame(width: Self.barWidth, height: 6)
                }
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
        .frame(minHeight: message.stroke == nil ? 52 : 64)
        .fixedSize()
    }
}

struct LevelBar: View {
    let level: Double

    var body: some View {
        GeometryReader { bar in
            Capsule().fill(.quaternary)
            Capsule().fill(.primary)
                .frame(width: max(bar.size.width * min(max(level, 0), 1), level > 0 ? bar.size.height : 0))
        }
    }
}

/// Replays the drawing from start to finish.
private struct DrawnOnInk: View {
    let stroke: Stroke
    let failed: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ViewState private var progress = 0.0

    var body: some View {
        Ink(stroke: stroke, lineWidth: 4.5, progress: reduceMotion ? 1 : progress)
            .fill(failed ? AnyShapeStyle(.secondary) : AnyShapeStyle(Color.accentColor))
            .onAppear { withAnimation(.easeInOut(duration: 0.38)) { progress = 1 } }
    }
}
