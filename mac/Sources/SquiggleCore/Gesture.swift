import Foundation

public struct KeyCombo: Codable, Equatable, Sendable {
    public var keyCode: UInt16
    public var modifiers: UInt64
    public var label: String
    public init(keyCode: UInt16, modifiers: UInt64, label: String) {
        self.keyCode = keyCode; self.modifiers = modifiers; self.label = label
    }
}

public enum Action: Codable, Equatable, Sendable {
    case openApp(path: String)
    case nextTrack, previousTrack, playPause
    case volumeUp, volumeDown, mute
    case openURL(String)
    case keystroke(KeyCombo?)
    case runShortcut(String)
    case typeText(String)
    case nothing
}

/// What a gesture does while one particular app is in front.
public struct AppAction: Codable, Equatable, Identifiable, Sendable {
    public var bundleID: String
    public var path: String
    public var action: Action
    /// A plainer name than the action's own, such as "Back" for ⌘[.
    public var title: String?
    public var id: String { bundleID }

    public init(bundleID: String, path: String, action: Action, title: String? = nil) {
        self.bundleID = bundleID; self.path = path; self.action = action; self.title = title
    }
}

public struct Gesture: Codable, Identifiable, Equatable, Sendable {
    public var id: UUID
    public var name: String
    public var examples: [Stroke]
    /// Built-in shapes match drawn from either end. Recorded ones keep their direction,
    /// so a left swipe and a right swipe can do different things.
    public var eitherDirection: Bool
    public var action: Action
    public var enabled: Bool
    public var appActions: [AppAction]
    /// Matches any quick back-and-forth instead of the examples.
    public var isScribble: Bool

    public init(id: UUID = UUID(), name: String, examples: [Stroke], eitherDirection: Bool = false,
                action: Action, enabled: Bool = true, appActions: [AppAction] = [], isScribble: Bool = false) {
        self.id = id; self.name = name; self.examples = examples
        self.eitherDirection = eitherDirection; self.action = action; self.enabled = enabled
        self.appActions = appActions; self.isScribble = isScribble
    }

    /// What to do with this app in front, and a name for it if it has one.
    public func action(for bundleID: String?) -> (action: Action, title: String?) {
        appActions.first { $0.bundleID == bundleID }.map { ($0.action, $0.title) } ?? (action, nil)
    }
}

extension Gesture {
    /// Files saved by earlier versions lack the newer settings.
    public init(from decoder: Decoder) throws {
        let saved = try decoder.container(keyedBy: CodingKeys.self)
        self.init(id: try saved.decode(UUID.self, forKey: .id),
                  name: try saved.decode(String.self, forKey: .name),
                  examples: try saved.decode([Stroke].self, forKey: .examples),
                  eitherDirection: try saved.decode(Bool.self, forKey: .eitherDirection),
                  action: try saved.decode(Action.self, forKey: .action),
                  enabled: try saved.decode(Bool.self, forKey: .enabled),
                  appActions: try saved.decodeIfPresent([AppAction].self, forKey: .appActions) ?? [],
                  isScribble: try saved.decodeIfPresent(Bool.self, forKey: .isScribble) ?? false)
    }
}

public struct Configuration: Codable, Equatable, Sendable {
    public var gestures: [Gesture]
    public var edge: EdgeSettings
    /// Circling moves through a video while a browser is in front.
    public var isDialEnabled: Bool
    public var hotkey: Hotkey
    /// The small trackpad at the bottom left of the screen while the hotkey is held.
    public var showsMiniPad: Bool
    /// Which starter set this has been brought up to, so that removed gestures aren't added back.
    public var version: Int
    public static let currentVersion = 2

    public init(gestures: [Gesture], edge: EdgeSettings = EdgeSettings(), isDialEnabled: Bool = true,
                showsMiniPad: Bool = true, hotkey: Hotkey = .option, version: Int = Configuration.currentVersion) {
        self.gestures = gestures; self.edge = edge; self.isDialEnabled = isDialEnabled
        self.showsMiniPad = showsMiniPad; self.hotkey = hotkey; self.version = version
    }

    public func makeRecognizer(excluding excluded: UUID? = nil) -> Recognizer {
        var recognizer = Recognizer()
        for gesture in gestures where gesture.enabled && gesture.id != excluded {
            if gesture.isScribble { recognizer.scribble = gesture.id; continue }
            recognizer.add(id: gesture.id, examples: gesture.examples, eitherDirection: gesture.eitherDirection)
        }
        return recognizer
    }

    public func makeGuesser() -> Guesser {
        Guesser(gestures.filter(\.enabled))
    }

    public static func starter(spotifyPath: String) -> Configuration {
        var configuration = Configuration(gestures: [
            Gesture(name: "S", examples: Shapes.variants(Shapes.s), eitherDirection: true,
                    action: .openApp(path: spotifyPath)),
            Gesture(name: ">", examples: Shapes.variants(Shapes.right), eitherDirection: true, action: .nextTrack),
            Gesture(name: "<", examples: Shapes.variants(Shapes.left), eitherDirection: true, action: .previousTrack),
            Gesture(name: "^", examples: Shapes.variants(Shapes.up), eitherDirection: true, action: .volumeUp),
            Gesture(name: "v", examples: Shapes.variants(Shapes.down), eitherDirection: true, action: .volumeDown),
        ], version: 1)
        configuration.upgrade()
        return configuration
    }

    /// Adds what is new since the file was saved, leaving alone any gesture the user has changed.
    public mutating func upgrade() {
        guard version < 2 else { return }
        version = 2
        for index in gestures.indices where gestures[index].appActions.isEmpty {
            switch (gestures[index].name, gestures[index].action) {
            case ("<", .previousTrack): gestures[index].appActions = Browser.actions(.back, title: "Back")
            case (">", .nextTrack): gestures[index].appActions = Browser.actions(.forward, title: "Forward")
            default: break
            }
        }
        if !gestures.contains(where: \.isScribble) {
            gestures.append(Gesture(name: "Scribble", examples: [Shapes.scribble], eitherDirection: true, action: .nothing,
                                    appActions: Browser.actions(.closeTab, title: "Close tab"), isScribble: true))
        }
    }
}

extension Configuration {
    public init(from decoder: Decoder) throws {
        let saved = try decoder.container(keyedBy: CodingKeys.self)
        self.init(gestures: try saved.decode([Gesture].self, forKey: .gestures),
                  edge: try saved.decode(EdgeSettings.self, forKey: .edge),
                  isDialEnabled: try saved.decodeIfPresent(Bool.self, forKey: .isDialEnabled) ?? true,
                  showsMiniPad: try saved.decodeIfPresent(Bool.self, forKey: .showsMiniPad) ?? true,
                  // Command was the only choice before this was saved.
                  hotkey: try saved.decodeIfPresent(Hotkey.self, forKey: .hotkey) ?? .command,
                  version: try saved.decodeIfPresent(Int.self, forKey: .version) ?? 1)
    }
}

/// The browsers Squiggle knows how to work with.
public enum Browser: String, CaseIterable, Sendable {
    case chrome = "com.google.Chrome", safari = "com.apple.Safari"

    public var path: String {
        switch self {
        case .chrome: "/Applications/Google Chrome.app"
        case .safari: "/Applications/Safari.app"
        }
    }

    static func actions(_ keys: KeyCombo, title: String) -> [AppAction] {
        allCases.map { AppAction(bundleID: $0.rawValue, path: $0.path, action: .keystroke(keys), title: title) }
    }
}

public extension KeyCombo {
    private static let command: UInt64 = 0x100000
    static let back = KeyCombo(keyCode: 33, modifiers: command, label: "⌘[")
    static let forward = KeyCombo(keyCode: 30, modifiers: command, label: "⌘]")
    static let closeTab = KeyCombo(keyCode: 13, modifiers: command, label: "⌘W")
    // Arrow keys always carry the function and keypad flags.
    static let rightArrow = KeyCombo(keyCode: 124, modifiers: 0xA00000, label: "→")
    static let leftArrow = KeyCombo(keyCode: 123, modifiers: 0xA00000, label: "←")
}

/// Starter shapes on a 40 mm square, y pointing up.
public enum Shapes {
    public static let right: Stroke = [Point(8, 38), Point(32, 20), Point(8, 2)]
    public static let left: Stroke = [Point(32, 38), Point(8, 20), Point(32, 2)]
    public static let up: Stroke = [Point(2, 8), Point(20, 32), Point(38, 8)]
    public static let down: Stroke = [Point(2, 32), Point(20, 8), Point(38, 32)]
    public static let scribble: Stroke = (0...6).map { Point($0 % 2 == 0 ? 2 : 38, 32 - Double($0) * 4) }
    /// Two arcs: over the top and down the left, then down the right and under.
    public static let s: Stroke = {
        func arc(_ cy: Double, from: Double, to: Double) -> Stroke {
            (0...24).map { i in
                let a = (from + (to - from) * Double(i) / 24) * .pi / 180
                return Point(20 + 10 * cos(a), cy + 9 * sin(a))
            }
        }
        return arc(29, from: 30, to: 270) + arc(11, from: 90, to: -150).dropFirst()
    }()

    /// The whole shape, then with its start or its end cut short, since people rarely draw
    /// both halves the same length.
    public static func variants(_ stroke: Stroke) -> [Stroke] {
        let steps = stroke.resampled(to: 41)
        return [stroke, Array(steps.dropFirst(4)), Array(steps.dropLast(4))]
    }
}
