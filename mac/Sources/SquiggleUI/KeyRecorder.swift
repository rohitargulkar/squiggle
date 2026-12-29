import AppKit
import Carbon.HIToolbox
import SquiggleCore

/// Captures the next key press, with its modifiers, before anything else in the app sees it.
@MainActor
final class KeyRecorder: ObservableObject {
    @Published private(set) var isListening = false
    private var monitor: Any?
    private var systemShortcutsOff: UnsafeMutableRawPointer?
    private var cancellingClick: Int?

    func toggle(onCapture: @escaping (KeyCombo) -> Void) {
        // The click that lands on the button while listening has already stopped it.
        if let event = NSApp.currentEvent, event.type == .leftMouseUp, event.eventNumber == cancellingClick {
            cancellingClick = nil
            return
        }
        isListening ? stop() : start(onCapture: onCapture)
    }

    func stop() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        if let systemShortcutsOff { PopSymbolicHotKeyMode(systemShortcutsOff) }
        systemShortcutsOff = nil
        if isListening { isListening = false }
    }

    private func start(onCapture: @escaping (KeyCombo) -> Void) {
        cancellingClick = nil
        isListening = true
        // Lets combinations macOS keeps for itself, such as ⇧⌘4, be recorded instead of run.
        // It has no effect until Squiggle is allowed to press keys.
        systemShortcutsOff = PushSymbolicHotKeyMode(OptionBits(kHIHotKeyModeAllDisabled))
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .leftMouseDown, .rightMouseDown]) { [weak self] event in
            guard let self else { return event }
            guard event.type == .keyDown else {
                self.stop()
                self.cancellingClick = event.eventNumber
                return event
            }
            let combo = KeyCombo(event)
            let isCancel = combo.keyCode == UInt16(kVK_Escape) && event.modifierFlags.isDisjoint(with: .chosenByUser)
            self.stop()
            if !isCancel { onCapture(combo) }
            return nil
        }
    }
}

private extension NSEvent.ModifierFlags {
    static let chosenByUser: Self = [.control, .option, .shift, .command]
}

extension KeyCombo {
    /// `modifiers` uses the event's own flag bits, which NSEvent and CGEvent share. The function and
    /// keypad bits stay in because macOS ignores combinations like ⌃→ without them.
    init(_ event: NSEvent) {
        let flags = event.modifierFlags.intersection([.control, .option, .shift, .command, .function, .numericPad])
        let plainKey = event.characters(byApplyingModifiers: []) ?? ""
        self.init(keyCode: event.keyCode, modifiers: UInt64(flags.rawValue),
                  label: Self.label(keyCode: event.keyCode, flags: flags, character: plainKey))
    }

    static func label(keyCode: UInt16, flags: NSEvent.ModifierFlags, character: String) -> String {
        var label = ""
        if flags.contains(.control) { label += "⌃" }
        if flags.contains(.option) { label += "⌥" }
        if flags.contains(.shift) { label += "⇧" }
        if flags.contains(.command) { label += "⌘" }
        if let name = keyNames[Int(keyCode)] { return label + name }
        // Arrows and F-keys always carry the function flag; on a letter it means the globe key was held.
        if flags.contains(.function) { label = "fn " + label }
        return label + (character.isEmpty ? "Key \(keyCode)" : character.uppercased())
    }

    private static let keyNames: [Int: String] = [
        kVK_Return: "↩", kVK_ANSI_KeypadEnter: "⌤", kVK_Tab: "⇥", kVK_Space: "Space", kVK_Delete: "⌫",
        kVK_ForwardDelete: "⌦", kVK_Escape: "⎋", kVK_Home: "↖", kVK_End: "↘", kVK_PageUp: "⇞", kVK_PageDown: "⇟",
        kVK_LeftArrow: "←", kVK_RightArrow: "→", kVK_UpArrow: "↑", kVK_DownArrow: "↓", kVK_Help: "Help",
        kVK_F1: "F1", kVK_F2: "F2", kVK_F3: "F3", kVK_F4: "F4", kVK_F5: "F5", kVK_F6: "F6", kVK_F7: "F7",
        kVK_F8: "F8", kVK_F9: "F9", kVK_F10: "F10", kVK_F11: "F11", kVK_F12: "F12", kVK_F13: "F13",
        kVK_F14: "F14", kVK_F15: "F15", kVK_F16: "F16", kVK_F17: "F17", kVK_F18: "F18", kVK_F19: "F19", kVK_F20: "F20",
    ]
}
