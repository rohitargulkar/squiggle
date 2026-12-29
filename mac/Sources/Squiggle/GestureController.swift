import AppKit
import SquiggleActions
import SquiggleCore
import SquiggleUI

/// Connects the trackpad to the recognizer, the recognizer to actions, and results to the screen.
@MainActor
final class GestureController {
    private let model: AppModel
    private let runner: ActionRunner
    private let hud = HUD()
    private let miniPad = MiniPad()
    private var hotkeyTimer: Timer?
    private var hotkeySince: Double?
    private var activity: NSObjectProtocol?
    private let monitor = TrackpadMonitor()
    private var engines: [TrackpadMonitor.DeviceID: TouchEngine] = [:]
    private var recognizer: Recognizer
    private var guesser: Guesser
    private var guess: (id: UUID?, time: Double) = (nil, 0)
    /// Where the pointer was when the finger came down, so a gesture can leave it there.
    private var pointerHome: CGPoint?
    private let frontApp = FrontApp()
    private var learner = ShapeLearner()
    /// Where to return after a peek, once the peeked app has finished opening.
    private var peek: (origin: NSRunningApplication, opening: Task<Void, Never>)?
    private var dial = (turned: 0.0, steps: 0)
    private var lastFrame: (device: TrackpadMonitor.DeviceID, touches: [Touch], time: Double)?
    private var restTimer: Timer?

    /// Live ink is only published while the settings window can show it.
    var showsLiveInk = false { didSet { if !showsLiveInk { model.liveStroke = [] } } }

    init(model: AppModel, runner: ActionRunner) {
        self.model = model
        self.runner = runner
        recognizer = model.configuration.makeRecognizer()
        guesser = model.configuration.makeGuesser()
        monitor.onFrame = { [weak self] in self?.handle($1, from: $0, at: $2) }
        monitor.onDevicesChanged = { [weak self] in self?.devicesChanged($0) }
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.monitor.devicesChanged() }
        }
    }

    var isSupported: Bool { monitor.isAvailable }

    func setRunning(_ running: Bool) {
        running ? monitor.start() : monitor.stop()
        hotkeyTimer?.invalidate()
        hotkeyTimer = nil
        if let activity { ProcessInfo.processInfo.endActivity(activity) }
        activity = nil
        guard running else { return miniPad.hide() }
        // macOS slows down timers in apps without a window, which would make the hotkey feel sluggish.
        activity = ProcessInfo.processInfo.beginActivity(options: .userInitiatedAllowingIdleSystemSleep, reason: "Watching for the hotkey")
        let timer = Timer(timeInterval: 0.1, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.watchHotkey() } }
        timer.tolerance = 0.03
        RunLoop.main.add(timer, forMode: .common)
        hotkeyTimer = timer
    }

    func configurationChanged(_ configuration: Configuration) {
        recognizer = configuration.makeRecognizer()
        guesser = configuration.makeGuesser()
        for id in engines.keys { engines[id]?.edge = configuration.edge }
    }

    // MARK: Actions

    func perform(_ action: Action) { Task { await run(action) } }

    private func run(_ action: Action, title: String? = nil, stroke: Stroke? = nil) async {
        let result = await runner.run(action)
        // The mini trackpad has already named the gesture.
        if miniPad.isVisible, stroke != nil, !result.failed, result.level == nil { return }
        report(title: result.failed ? result.title : title ?? result.title, symbol: result.symbol,
               stroke: stroke, level: result.level, failed: result.failed)
    }

    /// Says what happened in the mini trackpad if it is showing, and at the bottom of the screen if not.
    private func report(title: String, symbol: String, stroke: Stroke?, level: Double?, failed: Bool) {
        if miniPad.isVisible {
            miniPad.tell(title, symbol: symbol, tone: failed ? .problem : .understood, stroke: stroke, level: level)
        } else {
            hud.show(title: title, symbol: symbol, stroke: stroke, level: level, failed: failed)
        }
    }

    private func perform(_ gesture: Gesture, stroke: Stroke) {
        let (action, title) = gesture.action(for: frontApp.bundleID)
        guard action != .nothing else { return }
        returnPointer()
        // Drawing the shape for the app that is already in front goes back to the one before.
        if case .openApp(let path) = action, frontApp.isInFront(path), let previous = frontApp.previous, !previous.isTerminated {
            Task { await goBack(to: previous, stroke: stroke) }
        } else {
            Task { await run(action, title: title, stroke: stroke) }
        }
    }

    private func goBack(to app: NSRunningApplication, stroke: Stroke? = nil) async {
        guard let url = app.bundleURL else { return }
        // Asking the workspace works from the background, where activating the app directly may not.
        let result = await runner.run(.openApp(path: url.path))
        if stroke != nil || result.failed {
            report(title: result.failed ? result.title : "Back to \(result.title)", symbol: "arrow.uturn.backward",
                   stroke: stroke, level: nil, failed: result.failed)
        }
    }

    // MARK: Touches

    private func devicesChanged(_ sizes: [TrackpadMonitor.DeviceID: Point]) {
        engines = sizes.mapValues { TouchEngine(padSize: $0, edge: model.configuration.edge) }
        if let size = sizes.values.first { model.padSize = size }
        model.liveStroke = []
        lastFrame = nil
        endDrawing()
        endPeek()
        runner.endVolumeChange()
    }

    private func handle(_ touches: [Touch], from device: TrackpadMonitor.DeviceID, at time: Double) {
        guard var engine = engines[device] else { return }
        lastFrame = (device, touches, time)
        // While recording, a vertical stroke by the edge or a spiral is part of the drawing.
        engine.edge.enabled = model.configuration.edge.enabled && !model.isRecording
        engine.isDialEnabled = model.configuration.isDialEnabled && !model.isRecording && frontBrowser != nil
        let events = engine.process(touches, hotkey: InputState.state(of: model.configuration.hotkey), isTyping: InputState.isTyping, time: time)
        engines[device] = engine
        for event in events { handle(event, from: device) }
    }

    private var frontBrowser: Browser? { frontApp.bundleID.flatMap(Browser.init) }

    private func handle(_ event: TouchEngine.Event, from device: TrackpadMonitor.DeviceID) {
        switch event {
        case .strokeMoved(let stroke):
            if pointerHome == nil { pointerHome = InputState.pointer }
            if showsLiveInk { model.liveStroke = stroke }
            sketch(stroke)
            watchForRest()
        case .strokeFinished(let stroke):
            finish(stroke)
            endDrawing()
        case .strokeCancelled:
            miniPad.clear()
            endDrawing()
        case .strokeHeld(let stroke):
            if startPeek(stroke) {
                engines[device]?.beginHold()
                endDrawing()
            }
        case .holdEnded:
            endPeek()
        case .dialBegan:
            dial = (0, 0)
            restTimer?.invalidate()
            model.liveStroke = []
            returnPointer()
        case .dialTurned(let turns):
            returnPointer()
            turnDial(by: turns)
        case .dialEnded:
            endDrawing()
        case .edgeTouched:
            pointerHome = InputState.pointer
        case .edgeBegan:
            miniPad.clear()
            returnPointer()
        case .edgeMoved(let distance):
            // Moving the pointer back every frame holds it still while the finger slides.
            returnPointer()
            let result = runner.changeVolume(by: distance * model.configuration.edge.sensitivity)
            report(title: result.title, symbol: result.symbol, stroke: nil, level: result.level, failed: result.failed)
        case .edgeEnded:
            runner.endVolumeChange()
            pointerHome = nil
        }
    }

    // MARK: Mini trackpad

    /// Shows the mini trackpad once the hotkey has been held for a moment, so quick shortcuts don't flash it.
    private func watchHotkey() {
        let now = ProcessInfo.processInfo.systemUptime
        switch InputState.state(of: model.configuration.hotkey) {
        case .armed:
            let since = hotkeySince ?? now
            hotkeySince = since
            if now - since >= 0.3 { showMiniPad() }
        case .spent:
            hotkeySince = nil
            miniPad.hide()
        case .up:
            hotkeySince = nil
            miniPad.release()
        }
    }

    private func showMiniPad() {
        let edge = model.configuration.edge
        guard model.configuration.showsMiniPad else { return miniPad.hide() }
        miniPad.show(padSize: model.padSize, strip: edge.enabled ? edge.width / model.padSize.x : nil)
    }

    private func sketch(_ stroke: Stroke) {
        // A finger that is clearly drawing doesn't wait for the delay.
        if stroke.extent >= 3 { showMiniPad() }
        guard miniPad.isVisible else { return }
        miniPad.draw(stroke)
        // Thirty guesses a second look continuous, and the trackpad reports far more often.
        let now = ProcessInfo.processInfo.systemUptime
        guard !model.isRecording, now - guess.time >= 0.033 else { return }
        guess.time = now
        miniPad.show(progress(of: stroke))
    }

    /// What the unfinished drawing looks like, and what would happen if the finger lifted now.
    private func progress(of stroke: Stroke) -> MiniPad.Progress? {
        let guesses = guesser.guesses(for: stroke, keeping: guess.id)
        guard let first = guesses.first, let likeliest = gesture(first.id) else { return nil }
        guess.id = first.id

        if let match = recognizer.recognize(stroke), let ready = gesture(match.id) {
            let goesOn = match.id != first.id && first.score >= Recognizer.defaultThreshold && first.rest.count > 1
            return .init(text: ready.label(in: frontApp.bundleID), detail: goesOn ? "Lift now, or keep going for \(likeliest.shortName)" : "Lift your finger to run it",
                         match: match.score, tone: .understood, rest: goesOn ? first.rest : [])
        }
        guard first.score >= 0.8 else {
            // A short line hasn't had the chance to look like anything yet.
            return stroke.extent < Recognizer.minimumExtent ? nil
                : .init(text: "Not like any of yours", detail: "Nearest is \(likeliest.shortName)", match: first.score, tone: .problem)
        }
        let other = guesses.dropFirst().first { $0.score >= 0.8 }.flatMap { gesture($0.id) }
        return .init(text: likeliest.label(in: frontApp.bundleID), detail: other.map { "Could also be \($0.shortName)" } ?? "Keep going",
                     match: first.score, tone: .plain, rest: first.rest)
    }

    private func endDrawing() {
        guess = (nil, 0)
        model.liveStroke = []
        pointerHome = nil
        restTimer?.invalidate()
        restTimer = nil
    }

    private func returnPointer() {
        if let pointerHome { CGWarpMouseCursorPosition(pointerHome) }
    }

    // MARK: Drawings

    private func finish(_ stroke: Stroke) {
        if model.isRecording {
            // Settings explains when a drawing is too small. Under 4 mm is only a tap.
            guard stroke.extent >= 4 else { return }
            model.recordedStroke = stroke
            miniPad.tell("Recorded", symbol: "checkmark.circle.fill", tone: .understood, stroke: stroke)
            returnPointer()
            return
        }
        guard stroke.extent >= Recognizer.minimumExtent else {
            stroke.extent < 7 ? miniPad.clear() : miniPad.tell("Too small. Draw it bigger.", symbol: "arrow.up.left.and.arrow.down.right", tone: .plain)
            return
        }
        let match = recognizer.recognize(stroke), closest = recognizer.ranking(stroke).first
        if showsLiveInk {
            model.lastAttempt = .init(stroke: stroke, gestureID: match?.id, score: match?.score ?? closest?.score ?? 0)
        }
        if let gesture = gesture(match?.id) {
            let doesNothing = gesture.action(for: frontApp.bundleID).action == .nothing
            miniPad.tell(gesture.label(in: frontApp.bundleID), symbol: doesNothing ? "minus.circle" : "checkmark.circle.fill",
                         tone: doesNothing ? .plain : .understood, stroke: stroke)
            perform(gesture, stroke: stroke)
        } else if match == nil {
            let nearest = closest.flatMap { near in gesture(near.id).map { " Closest is “\($0.label(in: nil))”, \(Int(near.score * 100))%." } }
            miniPad.tell("No match.\(nearest ?? "")", symbol: "questionmark.circle.fill", tone: .problem, stroke: stroke)
            learn(stroke, closest: closest)
        }
    }

    private func gesture(_ id: UUID?) -> Gesture? { model.configuration.gestures.first { $0.id == id } }

    // MARK: Peeking

    private func startPeek(_ stroke: Stroke) -> Bool {
        guard !model.isRecording, let gesture = gesture(recognizer.recognize(stroke)?.id), let origin = frontApp.current,
              case .openApp(let path) = gesture.action(for: frontApp.bundleID).action, !frontApp.isInFront(path) else { return false }
        returnPointer()
        let name = FileManager.default.displayName(atPath: path).replacingOccurrences(of: ".app", with: "")
        miniPad.tell("Peeking at \(name). Lift to go back.", symbol: "eye.fill", tone: .understood, stroke: stroke)
        peek = (origin, Task { await run(.openApp(path: path), stroke: stroke) })
        return true
    }

    private func endPeek() {
        guard let peek else { return }
        self.peek = nil
        Task {
            await peek.opening.value
            if !peek.origin.isTerminated { await goBack(to: peek.origin) }
        }
    }

    /// Catches a resting finger even if the trackpad stops reporting one that doesn't move.
    private func watchForRest() {
        guard restTimer == nil else { return }
        restTimer = .scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, let last = self.lastFrame else { return }
                let now = ProcessInfo.processInfo.systemUptime
                if now - last.time > 0.08 { self.handle(last.touches, from: last.device, at: now) }
            }
        }
    }

    // MARK: Dial

    private func turnDial(by turns: Double) {
        dial.turned += turns
        while abs(dial.turned) >= 0.25 {
            let forward = dial.turned > 0
            dial.turned -= forward ? 0.25 : -0.25
            dial.steps += forward ? 1 : -1
            let result = runner.press(forward ? .rightArrow : .leftArrow)
            let title = dial.steps == 0 ? "Where you started" : "\(dial.steps > 0 ? "Forward" : "Back") ×\(abs(dial.steps))"
            report(title: result.failed ? result.title : title, symbol: result.failed ? result.symbol : dial.steps < 0 ? "gobackward" : "goforward",
                   stroke: nil, level: nil, failed: result.failed)
        }
    }

    // MARK: Learning

    private func learn(_ stroke: Stroke, closest: Recognizer.Match?) {
        guard !frontApp.isSquiggle, let app = frontApp.current else { return }
        let progress = learner.offer(stroke, closest: closest?.score ?? 0, time: ProcessInfo.processInfo.systemUptime)
        guard progress != .nothing else { return }
        returnPointer()
        let browser = frontBrowser
        Task {
            guard let (action, name) = await link(to: app, browser: browser) else { return }
            switch progress {
            case .nothing: break
            case .onceMore:
                let nearMiss = closest.flatMap { $0.score >= 0.75 ? gesture($0.id)?.name : nil }
                report(title: nearMiss.map { "Not quite “\($0)”. Once more links it to \(name)" } ?? "Draw it once more to link it to \(name)",
                       symbol: "plus.circle", stroke: stroke, level: nil, failed: false)
            case .learned(let drawings):
                model.configuration.gestures.append(Gesture(name: "", examples: drawings, action: action))
                report(title: "Saved. Draw it to open \(name)", symbol: "checkmark.circle.fill", stroke: stroke, level: nil, failed: false)
            }
        }
    }

    /// The page in front, or the app itself when there is no page to link to.
    private func link(to app: NSRunningApplication, browser: Browser?) async -> (Action, name: String)? {
        if let browser, let address = await FrontPage.address(in: browser), let host = address.host() {
            return (.openURL(address.absoluteString), host.hasPrefix("www.") ? String(host.dropFirst(4)) : host)
        }
        guard let url = app.bundleURL else { return nil }
        return (.openApp(path: url.path), app.localizedName ?? url.deletingPathExtension().lastPathComponent)
    }
}
