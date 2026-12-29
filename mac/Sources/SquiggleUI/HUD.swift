import AppKit
import SwiftUI
import SquiggleCore

/// A brief confirmation near the bottom of the screen. It never takes focus or clicks.
@MainActor
public final class HUD {
    private let state = HUDState()
    private var panel: NSPanel?
    private var hosting: NSHostingView<HUDContent>?
    private var fadeOut: Task<Void, Never>?
    private var screen: NSScreen?

    private static let holdTime = 1.0
    private static let failureHoldTime = 1.6
    private static let distanceFromBottom: CGFloat = 72

    public init() {}

    /// Brief confirmation. `stroke` is what the user actually drew, shown as ink; nil for edge slides.
    /// `level` (0...1) shows a volume bar. Calling again while visible updates in place.
    public func show(title: String, symbol: String, stroke: Stroke?, level: Double?, failed: Bool) {
        let panel = self.panel ?? makePanel()
        let isFresh = fadeOut == nil

        let message = HUDState.Message(title: title, symbol: symbol, stroke: stroke, level: level, failed: failed)
        if stroke != nil { state.drawing += 1 }
        if state.message != message { state.message = message }

        if isFresh { screen = OverlayPanel.screenWithPointer }
        position(panel)
        if isFresh || panel.alphaValue < 1 {
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0
                panel.animator().alphaValue = 1
            }
        }
        panel.orderFrontRegardless()
        // Longer messages need time to read.
        scheduleFadeOut(after: max(failed ? Self.failureHoldTime : Self.holdTime, Double(title.count) * 0.06))

        // Edge slides call this many times a second, and the volume itself is audible.
        if stroke != nil || failed { OverlayPanel.announce(title) }
    }

    private func position(_ panel: NSPanel) {
        guard let hosting, let screen = screen ?? NSScreen.main else { return }
        let size = hosting.fittingSize, area = screen.visibleFrame
        let frame = NSRect(x: (screen.frame.midX - size.width / 2).rounded(), y: area.minY + Self.distanceFromBottom,
                           width: size.width, height: size.height)
        guard frame != panel.frame else { return }
        panel.setFrame(frame, display: true)
        panel.invalidateShadow()
    }

    private func scheduleFadeOut(after delay: Double) {
        fadeOut?.cancel()
        fadeOut = Task { [weak self] in
            try? await Task.sleep(for: .seconds(delay))
            if !Task.isCancelled { self?.fade() }
        }
    }

    private func fade() {
        guard let panel, let fading = fadeOut else { return }
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0.25
            panel.animator().alphaValue = 0
        } completionHandler: { [weak self] in
            MainActor.assumeIsolated {
                // Shown again during the fade: a newer timer is in charge now.
                guard let self, self.fadeOut == fading else { return }
                self.fadeOut = nil
                panel.orderOut(nil)
            }
        }
    }

    private func makePanel() -> NSPanel {
        let hosting = NSHostingView(rootView: HUDContent(state: state))
        let panel = OverlayPanel.make(content: hosting, cornerRadius: HUDContent.cornerRadius)
        self.panel = panel
        self.hosting = hosting
        return panel
    }
}
