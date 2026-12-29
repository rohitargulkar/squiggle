import Foundation
import SquiggleCore

/// The kinds of action people choose between, before filling in which app, page or keys.
enum ActionKind: CaseIterable, Identifiable {
    case openApp, openURL, runShortcut, keystroke, typeText
    case playPause, nextTrack, previousTrack
    case volumeUp, volumeDown, mute
    case nothing

    static let groups: [[ActionKind]] = [
        [.openApp, .openURL, .runShortcut, .keystroke, .typeText],
        [.playPause, .nextTrack, .previousTrack],
        [.volumeUp, .volumeDown, .mute],
        [.nothing],
    ]

    var id: Self { self }

    var title: String {
        switch self {
        case .openApp: "Open an app"
        case .openURL: "Open a web page"
        case .runShortcut: "Run a shortcut"
        case .keystroke: "Press keys"
        case .typeText: "Type text"
        case .nothing: "Nothing"
        case .playPause: "Play or pause"
        case .nextTrack: "Next song"
        case .previousTrack: "Previous song"
        case .volumeUp: "Volume up"
        case .volumeDown: "Volume down"
        case .mute: "Mute"
        }
    }

    var symbol: String {
        switch self {
        case .openApp: "arrow.up.forward.app"
        case .openURL: "globe"
        case .runShortcut: "square.stack.3d.up"
        case .keystroke: "keyboard"
        case .typeText: "text.cursor"
        case .nothing: "minus.circle"
        case .playPause: "playpause"
        case .nextTrack: "forward.end"
        case .previousTrack: "backward.end"
        case .volumeUp: "speaker.plus"
        case .volumeDown: "speaker.minus"
        case .mute: "speaker.slash"
        }
    }

    /// The action before the user has filled anything in.
    var blank: Action {
        switch self {
        case .openApp: .openApp(path: "")
        case .openURL: .openURL("")
        case .runShortcut: .runShortcut("")
        case .keystroke: .keystroke(nil)
        case .typeText: .typeText("")
        case .nothing: .nothing
        case .playPause: .playPause
        case .nextTrack: .nextTrack
        case .previousTrack: .previousTrack
        case .volumeUp: .volumeUp
        case .volumeDown: .volumeDown
        case .mute: .mute
        }
    }
}

extension Action {
    var kind: ActionKind {
        switch self {
        case .openApp: .openApp
        case .openURL: .openURL
        case .runShortcut: .runShortcut
        case .keystroke: .keystroke
        case .typeText: .typeText
        case .nothing: .nothing
        case .playPause: .playPause
        case .nextTrack: .nextTrack
        case .previousTrack: .previousTrack
        case .volumeUp: .volumeUp
        case .volumeDown: .volumeDown
        case .mute: .mute
        }
    }

    /// What it does in a few words, such as "Open Spotify".
    var summary: String {
        switch self {
        case .openApp(let path) where !path.isEmpty: "Open \(Self.appName(path))"
        case .openURL(let address) where !address.isEmpty: "Open \(Self.shortAddress(address))"
        case .runShortcut(let name) where !name.isEmpty: "Run “\(name)”"
        case .keystroke(let combo?): "Press \(combo.label)"
        case .typeText(let text) where !text.isEmpty: "Type “\(text.count > 24 ? text.prefix(23) + "…" : text[...])”"
        default: kind.title
        }
    }

    /// Whether it presses keys in the app in front.
    var needsKeyAccess: Bool { kind == .keystroke || kind == .typeText }

    /// Whether everything the action needs has been filled in.
    var isComplete: Bool {
        switch self {
        case .openApp(let path): !path.isEmpty
        case .openURL(let address): !address.isEmpty && URL(string: address) != nil
        case .runShortcut(let name): !name.isEmpty
        case .keystroke(let combo): combo != nil
        case .typeText(let text): !text.isEmpty
        default: true
        }
    }

    static func appName(_ path: String) -> String {
        URL(fileURLWithPath: path).deletingPathExtension().lastPathComponent
    }

    /// Adds https:// when someone types just "example.com".
    static func completeAddress(_ typed: String) -> String {
        let address = typed.trimmingCharacters(in: .whitespaces)
        guard !address.isEmpty else { return "" }
        // "example.com:8080" parses as a scheme called "example.com".
        if let scheme = URL(string: address)?.scheme, !scheme.contains("."), scheme != "localhost" { return address }
        return "https://" + address
    }

    private static func shortAddress(_ address: String) -> String {
        guard let host = URL(string: address)?.host() else { return address }
        return host.hasPrefix("www.") ? String(host.dropFirst(4)) : host
    }
}

extension SavedGesture {
    /// What it does, for the sidebar.
    var summary: String {
        guard let first = appActions.first else { return action.summary }
        // The same thing in every app it is set up for, such as going back in both browsers.
        let shared = appActions.allSatisfy { $0.action == first.action } ? first.title ?? first.action.summary : "\(appActions.count) apps"
        guard action == .nothing else { return "\(action.summary) · \(shared)" }
        return appActions.allSatisfy { Browser(rawValue: $0.bundleID) != nil } ? "\(shared) in browsers" : shared
    }

    /// Its name without a leading "Open", as in "Could also be Netflix".
    public var shortName: String {
        displayName.lowercased().hasPrefix("open ") ? String(displayName.dropFirst(5)) : displayName
    }

    /// Names the gesture and what it does with this app in front, such as "S · Open Spotify".
    public func label(in bundleID: String?) -> String {
        let (action, title) = action(for: bundleID)
        if action == .nothing { return "\(displayName) does nothing here" }
        let does = title ?? action.summary
        // A longer name usually says what it does already.
        return displayName == does || displayName.count > 10 ? displayName : "\(displayName) · \(does)"
    }
}
