import AppKit
import CoreAudio
import SquiggleCore
@testable import SquiggleActions

// These run on someone's own Mac while they use it: nothing here makes a sound, takes focus,
// opens a page, runs a shortcut of theirs, prompts for a permission or controls their player.

if Bundle.main.bundleIdentifier == SilentPlayer.bundleID { try SilentPlayer.run() }

var failures = 0
func check(_ passed: Bool, _ what: String) {
    print(passed ? "ok     " : "FAILED ", what)
    if !passed { failures += 1 }
}
func skip(_ what: String) { print("skipped", what) }

let runner = ActionRunner()
await checkVolume()
checkURLs()
checkKeys()
await checkShortcuts()
await checkText()
await checkFailures()
try await checkAppAndMedia()
print(failures == 0 ? "All checks passed" : "\(failures) failed")
if failures > 0 { exit(1) }

/// Checks a result, and that its SF Symbol exists.
func expect(_ result: ActionResult, _ title: String, failed: Bool = false) {
    let symbolExists = NSImage(systemSymbolName: result.symbol, accessibilityDescription: nil) != nil
    check(result.title == title && result.failed == failed && symbolExists, "\(title) [\(result.symbol)]")
}

@MainActor func checkVolume() async {
    guard let device = OutputDevice.current, let volume = device.volume, let muted = device.isMuted else {
        return skip("volume: this output has no volume or mute control")
    }
    defer {
        device.setVolume(volume)
        device.setMuted(muted)
        check(device.volume == volume && device.isMuted == muted, "volume and mute restored exactly")
    }
    func near(_ a: Double?, _ b: Double, _ tolerance: Double = 0.02) -> Bool { a.map { abs($0 - b) < tolerance } ?? false }

    // Move toward the middle, so there is always room for the step.
    let up = volume < 0.5
    let stepped = await runner.run(up ? .volumeUp : .volumeDown)
    let target = volume + (up ? 1.0 : -1.0) / 16
    check(near(stepped.level, target, 0.0001) && near(device.volume, target), "one step moves the volume by 1/16")
    device.setVolume(volume)

    var last = runner.changeVolume(by: 0), busy = 0.0
    for _ in 0..<100 {
        let start = Date()
        last = runner.changeVolume(by: (up ? 1.0 : -1.0) / 16 / 100)
        busy += Date().timeIntervalSince(start)
        try? await Task.sleep(for: .milliseconds(10)) // the rate of a real slide
    }
    runner.endVolumeChange()
    check(near(last.level, target, 0.0001) && near(device.volume, target), "100 tiny steps add up to 1/16")
    check(busy < 0.1, String(format: "a slide step takes %.2f ms of the main thread", busy * 10))

    device.setVolume(volume)
    device.setMuted(false)
    expect(await runner.run(.mute), "Muted")
    check(device.isMuted == true, "mute reached the device")
    expect(await runner.run(.mute), "Unmuted")
    device.setMuted(true)
    runner.endVolumeChange()
    expect(runner.changeVolume(by: -0.001), "Muted")
    expect(runner.changeVolume(by: 0.001), "Volume")
    check(device.isMuted == false, "raising the volume unmutes")
    runner.endVolumeChange()
}

@MainActor func checkURLs() {
    let expected: [(String, String?)] = [
        ("example.com", "https://example.com"), (" example.com/a?b=c \n", "https://example.com/a?b=c"),
        ("http://example.com", "http://example.com"), ("localhost:3000", "https://localhost:3000"),
        ("example.com:8080/x", "https://example.com:8080/x"), ("mailto:a@b.c", "mailto:a@b.c"),
        ("spotify:track:1", "spotify:track:1"), ("", nil), ("   ", nil), ("https://", nil), ("hello world", nil),
    ]
    for (text, url) in expected {
        check(ActionRunner.url(from: text)?.absoluteString == url, "address \(text.debugDescription) -> \(url ?? "rejected")")
    }
}

@MainActor func checkKeys() {
    let flags = NSEvent.ModifierFlags([.control, .shift])
    let events = ActionRunner.keyEvents(for: KeyCombo(keyCode: 0, modifiers: UInt64(flags.rawValue), label: "⌃⇧A"))
    check(events.map(\.type) == [.keyDown, .keyUp], "a keystroke is key down, then key up")
    check(events.allSatisfy { $0.flags == [.maskControl, .maskShift] }, "a keystroke has only its own modifiers")
    let arrow = ActionRunner.keyEvents(for: KeyCombo(keyCode: 124, modifiers: UInt64(NSEvent.ModifierFlags.control.rawValue), label: "⌃→"))
    check(arrow.allSatisfy { $0.flags == [.maskControl, .maskSecondaryFn, .maskNumericPad] }, "an arrow key keeps its own flags")
}

@MainActor func checkShortcuts() async {
    // Stays true only if the main thread kept running while the tool worked.
    var ticks = 0
    let timer = Timer.scheduledTimer(withTimeInterval: 0.005, repeats: true) { _ in ticks += 1 }
    let names = await ActionRunner.shortcutNames()
    timer.invalidate()
    check(ticks > 0 && !names.contains(""), "listed \(names.count) shortcut(s) without blocking the main thread")
    let missing = "squiggle-check-\(UUID().uuidString)"
    expect(await runner.run(.runShortcut(missing)), "The shortcut “\(missing)” failed", failed: true)
}

@MainActor func checkText() async {
    let text = "Zoë 👩‍👩‍👧 https://www.linkedin.com/in/someone?x=1&y=2 — ok"
    let pairs = ActionRunner.textEvents(for: text)
    func string(_ event: CGEvent) -> String {
        var length = 0, units = [UniChar](repeating: 0, count: 64)
        event.keyboardGetUnicodeString(maxStringLength: 64, actualStringLength: &length, unicodeString: &units)
        return String(decoding: units.prefix(length), as: UTF16.self)
    }
    check(pairs.map { string($0[0]) }.joined() == text, "typed text arrives whole, accents and emoji included")
    check(pairs.allSatisfy { $0.count == 2 && $0[0].type == .keyDown && $0[1].type == .keyUp && string($0[0]).utf16.count <= 20 }, "text is sent in short key presses")
    check(pairs.joined().allSatisfy { $0.flags.isDisjoint(with: [.maskCommand, .maskControl, .maskAlternate, .maskShift]) }, "typed text has no ⌘ in it")
    check(ActionRunner.keyEvents(for: .rightArrow).allSatisfy { $0.flags.isDisjoint(with: [.maskCommand, .maskShift]) }, "the dial's arrow keys have no ⌘ in them")
    check(ActionRunner.keyEvents(for: .closeTab).allSatisfy { $0.flags.contains(.maskCommand) }, "closing a tab is ⌘W")
    expect(await runner.run(.typeText("")), "No text is set for this gesture", failed: true)
    if !ActionRunner.canSendKeys {
        expect(await runner.run(.typeText("x")), "Allow Squiggle under System Settings > Privacy & Security > Accessibility", failed: true)
        check(ActionRunner.lastKeyPress == -.infinity, "nothing was typed")
    }
    for (output, expected) in [("https://github.com/a?b=c\n", "https://github.com/a?b=c"), ("chrome://newtab/", nil), ("", nil), ("missing value", nil), ("file:///etc/hosts", nil)] as [(String, String?)] {
        check(FrontPage.webAddress(output)?.absoluteString == expected, "page \"\(output.trimmingCharacters(in: .newlines))\" -> \(expected ?? "not linked")")
    }
}

@MainActor func checkFailures() async {
    expect(await runner.run(.openApp(path: "/Applications/No Such App.app")), "No Such App wasn't found", failed: true)
    expect(await runner.run(.openURL("")), "That isn't a web address", failed: true)
    expect(await runner.run(.keystroke(nil)), "No keys are set for this gesture", failed: true)
    if ActionRunner.canSendKeys {
        skip("keystroke without permission: this process has it")
    } else {
        expect(await runner.run(.keystroke(KeyCombo(keyCode: 90, modifiers: 0, label: "F20"))),
               "Allow Squiggle under System Settings > Privacy & Security > Accessibility", failed: true)
    }
}

@MainActor func checkAppAndMedia() async throws {
    guard !isAnythingPlaying() else { return skip("media and app launch: something is playing") }
    // Pause is harmless while nothing plays, and shows whether a paused player is waiting.
    guard await MediaRemote.send(.pause) == .noPlayer else { return skip("media and app launch: another player is open") }
    expect(await runner.media(.pause, title: "Paused", symbol: "pause.fill"), "Nothing is playing", failed: true)

    let folder = FileManager.default.temporaryDirectory.appendingPathComponent("squiggle-\(UUID().uuidString)")
    defer { try? FileManager.default.removeItem(at: folder) }
    let app = try SilentPlayer.makeApp(in: folder)
    expect(await runner.run(.openApp(path: app.path)), "Silent Player")
    let running = NSRunningApplication.runningApplications(withBundleIdentifier: SilentPlayer.bundleID)
    check(running.count == 1, "the app is running")
    defer { running.forEach { $0.forceTerminate() } }
    try await Task.sleep(for: .seconds(2))

    func received() -> [String] {
        ((try? String(contentsOf: SilentPlayer.log(for: app), encoding: .utf8)) ?? "").split(separator: "\n").map(String.init)
    }
    // Only skip and toggle once it is certain the commands go to the silent player.
    let accepted = await MediaRemote.send(.pause) == .accepted
    guard accepted, received() == ["pause"] else { return check(false, "the silent player became the current player") }
    expect(await runner.run(.nextTrack), "Next song")
    expect(await runner.run(.previousTrack), "Previous song")
    expect(await runner.run(.playPause), "Play/Pause")
    check(received() == ["pause", "next", "previous", "toggle"], "the player received \(received())")
}

func isAnythingPlaying() -> Bool {
    func read<T: BitwiseCopyable>(_ id: AudioObjectID, _ selector: AudioObjectPropertySelector, into values: inout [T]) {
        var address = AudioObjectPropertyAddress(mSelector: selector, mScope: kAudioObjectPropertyScopeGlobal, mElement: 0)
        var size = UInt32(values.count * MemoryLayout<T>.stride)
        AudioObjectGetPropertyData(id, &address, 0, nil, &size, &values)
    }
    var processes = [AudioObjectID](repeating: 0, count: 512)
    read(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyProcessObjectList, into: &processes)
    return processes.contains { id in
        var playing: [UInt32] = [0]
        if id != 0 { read(id, kAudioProcessPropertyIsRunningOutput, into: &playing) }
        return playing[0] != 0
    }
}
