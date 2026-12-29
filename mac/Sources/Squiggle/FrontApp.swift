import AppKit

/// Keeps track of the app in front and the one before it.
@MainActor
final class FrontApp {
    private(set) var current = NSWorkspace.shared.frontmostApplication
    private(set) var previous: NSRunningApplication?

    init() {
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main) { [weak self] note in
            let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication
            MainActor.assumeIsolated { self?.activated(app) }
        }
    }

    var bundleID: String? { current?.bundleIdentifier }
    var isSquiggle: Bool { current?.processIdentifier == ProcessInfo.processInfo.processIdentifier }

    func isInFront(_ path: String) -> Bool {
        guard let bundleID else { return false }
        return Bundle(path: path)?.bundleIdentifier == bundleID
    }

    private func activated(_ app: NSRunningApplication?) {
        guard let app, app != current else { return }
        // Menu bar apps and system panels aren't places to go back to.
        if let current, current.activationPolicy == .regular { previous = current }
        current = app
    }
}
