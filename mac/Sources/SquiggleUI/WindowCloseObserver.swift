import AppKit
import SwiftUI

/// Reports when the window closes or is ordered out.
struct WindowCloseObserver: NSViewRepresentable {
    let onClose: () -> Void

    func makeNSView(context: Context) -> ObserverView { ObserverView() }
    func updateNSView(_ view: ObserverView, context: Context) { view.onClose = onClose }

    final class ObserverView: NSView {
        var onClose: () -> Void = {}
        private var visibility: NSKeyValueObservation?

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            visibility = window?.observe(\.isVisible) { [weak self] window, _ in
                MainActor.assumeIsolated { if !window.isVisible { self?.onClose() } }
            }
        }
    }
}
