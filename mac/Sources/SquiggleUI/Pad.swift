import SwiftUI
import SquiggleCore

/// The surface of the user's trackpad, in its real proportions.
struct Pad<Content: View>: View {
    let size: Point
    var cornerRadius: CGFloat = 13
    @ViewBuilder var content: Content

    var body: some View {
        let outline = RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        ZStack { content }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Color(nsColor: .textBackgroundColor), in: outline)
            .clipShape(outline)
            .overlay(outline.strokeBorder(.primary.opacity(0.12)))
            .aspectRatio(size.x / size.y, contentMode: .fit)
    }
}

/// A small trackpad for lists, with either a shape or the volume strip on it.
struct PadThumbnail: View {
    enum Content: Equatable {
        case stroke(Stroke)
        /// Strip width as a fraction of the trackpad's width.
        case edge(Double)
    }

    let content: Content
    var width: CGFloat = 38

    var body: some View {
        let outline = RoundedRectangle(cornerRadius: width * 0.12, style: .continuous)
        ZStack(alignment: .trailing) {
            outline.fill(.quaternary.opacity(0.6))
            switch content {
            case .stroke(let stroke):
                Ink(stroke: stroke, lineWidth: width * 0.055).fill(.primary).padding(width * 0.09)
            case .edge(let fraction):
                Rectangle().fill(.primary.opacity(0.75)).frame(width: max(width * fraction, 3))
            }
        }
        .clipShape(outline)
        .frame(width: width, height: (width * 0.68).rounded())
        .accessibilityHidden(true)
    }
}

extension View {
    /// Reads as one image, even inside a form header, where everything would otherwise be a heading.
    func accessibilityDrawing() -> some View {
        accessibilityElement(children: .ignore)
            .accessibilityRemoveTraits(.isHeader)
            .accessibilityAddTraits(.isImage)
    }
}
