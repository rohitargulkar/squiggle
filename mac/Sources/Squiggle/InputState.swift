import AppKit
import SquiggleActions
import SquiggleCore

/// Reads the keyboard's state without watching what is typed. macOS reports how long ago the
/// last key press happened, never which key, and that needs no permission.
@MainActor
enum InputState {
    /// Not `.hidSystemState`: on macOS 27.3 it stayed frozen for days while the keyboard and trackpad were in use.
    private static let source = CGEventSourceStateID.combinedSessionState

    static func state(of hotkey: Hotkey) -> HotkeyState {
        // Asks about the keys themselves, because keys Squiggle presses change the reported modifier flags.
        guard hotkey.keyCodes.contains(where: isDown) else { return .up }
        guard !Hotkey.allModifiers.contains(where: { !hotkey.keyCodes.contains($0) && isDown($0) }) else { return .spent }
        // A key press or click since then means this press of the hotkey is for something else, such as ⌘C or ⌥-click.
        let sincePress = secondsSince(.flagsChanged)
        let used = sinceTyped < sincePress
            || [CGEventType.leftMouseDown, .rightMouseDown, .otherMouseDown].contains { secondsSince($0) < sincePress }
        return used ? .spent : .armed
    }

    static var isTyping: Bool { sinceTyped < 0.4 }

    static var pointer: CGPoint? { CGEvent(source: nil)?.location }

    /// Leaves out keys that Squiggle pressed itself.
    private static var sinceTyped: Double {
        let since = secondsSince(.keyDown), sinceOwn = ProcessInfo.processInfo.systemUptime - ActionRunner.lastKeyPress
        return abs(since - sinceOwn) < 0.05 ? .infinity : since
    }

    private static func isDown(_ key: UInt16) -> Bool { CGEventSource.keyState(source, key: key) }

    private static func secondsSince(_ type: CGEventType) -> Double {
        CGEventSource.secondsSinceLastEventType(source, eventType: type)
    }
}
