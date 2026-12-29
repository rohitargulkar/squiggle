import AppKit
import SquiggleCore

/// What happened, for the on-screen display.
public struct ActionResult: Equatable, Sendable {
    public var title: String
    public var symbol: String
    /// 0...1 when the action changed the volume.
    public var level: Double?
    public var failed: Bool
    public init(title: String, symbol: String, level: Double? = nil, failed: Bool = false) {
        self.title = title; self.symbol = symbol; self.level = level; self.failed = failed
    }

    static func failure(_ message: String) -> ActionResult {
        ActionResult(title: message, symbol: "exclamationmark.triangle.fill", failed: true)
    }
}

@MainActor public final class ActionRunner {
    /// Where a slide has got to. Steps add to this instead of reading the device back, because it
    /// may round what it stores, and because reads wait for any write in progress.
    private var slide: (device: OutputDevice, volume: Double, muted: Bool)?
    private let writer = VolumeWriter()

    public init() {}

    /// Runs the action and says what happened, for the on-screen display.
    public func run(_ action: Action) async -> ActionResult {
        switch action {
        case .openApp(let path): return await openApp(path)
        case .nextTrack: return await media(.next, title: "Next song", symbol: "forward.end.fill")
        case .previousTrack: return await media(.previous, title: "Previous song", symbol: "backward.end.fill")
        case .playPause: return await media(.togglePlayPause, title: "Play/Pause", symbol: "playpause.fill")
        case .volumeUp: return stepVolume(by: 1.0 / 16)
        case .volumeDown: return stepVolume(by: -1.0 / 16)
        case .mute: return toggleMute()
        case .openURL(let text): return await openURL(text)
        case .keystroke(let combo): return press(combo)
        case .runShortcut(let name): return await runShortcut(name)
        case .typeText(let text): return await type(text)
        case .nothing: return ActionResult(title: "Nothing", symbol: "minus")
        }
    }

    // MARK: Volume

    /// Adds a fraction (-1...1) to the output volume.
    public func changeVolume(by delta: Double) -> ActionResult {
        guard let device = OutputDevice.current else { return .failure("There is no sound output") }
        if slide?.device != device {
            guard let volume = device.volume else {
                return .failure("\(device.name) has no volume control the Mac can change")
            }
            slide = (device, volume, device.isMuted == true)
        }
        guard var now = slide else { return .failure("There is no sound output") }
        now.volume = min(max(now.volume + delta, 0), 1)
        writer.write(now.volume, to: device)
        if delta > 0, now.muted { now.muted = !device.setMuted(false) }
        slide = now
        return volumeResult(now.volume, muted: now.muted)
    }

    /// Forget any fractional volume being tracked; called when a slide ends.
    public func endVolumeChange() {
        writer.finish()
        slide = nil
    }

    private func stepVolume(by delta: Double) -> ActionResult {
        endVolumeChange()
        defer { endVolumeChange() }
        return changeVolume(by: delta)
    }

    private func toggleMute() -> ActionResult {
        guard let device = OutputDevice.current else { return .failure("There is no sound output") }
        guard let muted = device.isMuted, device.setMuted(!muted) else {
            return .failure("\(device.name) can't be muted from the Mac")
        }
        return volumeResult(device.volume, muted: !muted, title: "Unmuted")
    }

    private func volumeResult(_ volume: Double?, muted: Bool, title: String = "Volume") -> ActionResult {
        if muted { return ActionResult(title: "Muted", symbol: "speaker.slash.fill", level: 0) }
        let symbol = switch volume ?? 1 {
        case ..<0.01: "speaker.fill"
        case ..<0.34: "speaker.wave.1.fill"
        case ..<0.67: "speaker.wave.2.fill"
        default: "speaker.wave.3.fill"
        }
        return ActionResult(title: title, symbol: symbol, level: volume)
    }

    // MARK: Media

    func media(_ command: MediaRemote.Command, title: String, symbol: String) async -> ActionResult {
        switch await MediaRemote.send(command) {
        case .accepted: return ActionResult(title: title, symbol: symbol)
        case .noPlayer: return .failure("Nothing is playing")
        case .refused: return .failure("The player can't do that right now")
        case .unavailable: return .failure("Media control isn't available on this version of macOS")
        }
    }

    // MARK: Apps and links

    private func openApp(_ path: String) async -> ActionResult {
        var name = FileManager.default.displayName(atPath: path)
        // Finder's "show all extensions" setting puts the extension in the display name.
        if name.hasSuffix(".app") { name.removeLast(4) }
        if name.isEmpty { name = "The app" }
        guard FileManager.default.fileExists(atPath: path) else { return .failure("\(name) wasn't found") }
        do {
            try await NSWorkspace.shared.openApplication(at: URL(fileURLWithPath: path), configuration: .init())
            return ActionResult(title: name, symbol: "app.fill")
        } catch {
            return .failure("\(name) couldn't be opened")
        }
    }

    private func openURL(_ text: String) async -> ActionResult {
        guard let url = Self.url(from: text) else { return .failure("That isn't a web address") }
        let title = url.host(percentEncoded: false) ?? url.absoluteString
        do {
            try await NSWorkspace.shared.open(url, configuration: .init())
            return ActionResult(title: title, symbol: "globe")
        } catch {
            return .failure("\(title) couldn't be opened")
        }
    }

    static func url(from text: String) -> URL? {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        // "mailto:a@b.c" and "spotify:track:1" have a scheme; "example.com:8080" and "localhost:3000" have a port.
        let beforeColon = text.contains(":") ? text.prefix { $0 != ":" } : ""
        let hasScheme = text.contains("://")
            || !(beforeColon.isEmpty || beforeColon.contains(".") || beforeColon == "localhost")
        guard let url = URL(string: hasScheme ? text : "https://" + text), let scheme = url.scheme else { return nil }
        if ["http", "https"].contains(scheme.lowercased()), (url.host() ?? "").isEmpty { return nil }
        return url
    }

    // MARK: Keys

    public static var canSendKeys: Bool { AXIsProcessTrusted() }

    /// Shows macOS's own prompt for the permission.
    public static func requestKeyAccess() {
        AXIsProcessTrustedWithOptions([kAXTrustedCheckOptionPrompt.takeUnretainedValue(): true] as CFDictionary)
    }

    /// When Squiggle itself last pressed a key, in system uptime, so it isn't taken for the user typing.
    public private(set) static var lastKeyPress = -Double.infinity

    private static let needsKeyAccess = ActionResult.failure("Allow Squiggle under System Settings > Privacy & Security > Accessibility")

    private static func post(_ events: [CGEvent]) {
        events.forEach { $0.post(tap: .cgSessionEventTap) }
        lastKeyPress = ProcessInfo.processInfo.systemUptime
    }

    public func press(_ combo: KeyCombo?) -> ActionResult {
        guard let combo else { return .failure("No keys are set for this gesture") }
        guard Self.canSendKeys else { return Self.needsKeyAccess }
        let events = Self.keyEvents(for: combo)
        guard events.count == 2 else { return .failure("\(combo.label) couldn't be sent") }
        Self.post(events)
        return ActionResult(title: combo.label, symbol: "keyboard")
    }

    /// Key down, then key up.
    static func keyEvents(for combo: KeyCombo) -> [CGEvent] {
        // The user is holding the hotkey to draw. A private source and explicit flags keep it out of the keystroke.
        let source = CGEventSource(stateID: .privateState)
        return [true, false].compactMap { down in
            let event = CGEvent(keyboardEventSource: source, virtualKey: combo.keyCode, keyDown: down)
            // Arrow and function keys carry these two themselves, and system shortcuts look for them.
            let ownFlags = event?.flags.intersection([.maskSecondaryFn, .maskNumericPad]) ?? []
            event?.flags = ownFlags.union(CGEventFlags(rawValue: combo.modifiers))
            return event
        }
    }

    // MARK: Text

    private func type(_ text: String) async -> ActionResult {
        guard !text.isEmpty else { return .failure("No text is set for this gesture") }
        guard Self.canSendKeys else { return Self.needsKeyAccess }
        // Apps could take letters for shortcuts while the hotkey is still down.
        guard await modifiersAreReleased(within: 5) else { return .failure("Let go of the key to type the text") }
        for events in Self.textEvents(for: text) {
            Self.post(events)
            try? await Task.sleep(for: .milliseconds(4))
        }
        return ActionResult(title: "Typed your text", symbol: "text.cursor")
    }

    private func modifiersAreReleased(within seconds: Double) async -> Bool {
        for _ in 0..<Int(seconds * 50) {
            if !Hotkey.allModifiers.contains(where: { CGEventSource.keyState(.combinedSessionState, key: $0) }) { return true }
            try? await Task.sleep(for: .milliseconds(20))
        }
        return false
    }

    /// Key down and up pairs that carry the text itself, so the keyboard layout doesn't matter.
    static func textEvents(for text: String) -> [[CGEvent]] {
        // macOS cuts off anything past 20 units in one event.
        var chunks: [[UniChar]] = [[]]
        for character in text {
            let units = Array(String(character).utf16)
            if chunks[chunks.count - 1].count + units.count > 20 { chunks.append([]) }
            chunks[chunks.count - 1] += units
        }
        let source = CGEventSource(stateID: .privateState)
        return chunks.map { chunk in
            [true, false].compactMap { down in
                let event = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: down)
                event?.flags = []
                event?.keyboardSetUnicodeString(stringLength: chunk.count, unicodeString: chunk)
                return event
            }
        }
    }

    // MARK: Shortcuts

    private func runShortcut(_ name: String) async -> ActionResult {
        guard !name.isEmpty else { return .failure("No shortcut is chosen for this gesture") }
        // A shortcut can run for minutes, so report it as started if it hasn't failed quickly.
        let status = await firstAnswer(within: 1.5) { answer in
            Task { answer(await ShortcutsTool.run(["run", "--", name]).status) }
        }
        guard (status ?? 0) == 0 else { return .failure("The shortcut “\(name)” failed") }
        return ActionResult(title: name, symbol: "bolt.fill")
    }

    public static func shortcutNames() async -> [String] {
        let (status, output) = await ShortcutsTool.run(["list"])
        return status == 0 ? output.split(separator: "\n").map(String.init) : []
    }
}
