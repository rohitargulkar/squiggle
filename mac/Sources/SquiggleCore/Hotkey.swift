/// The key held down while drawing.
public enum Hotkey: String, Codable, CaseIterable, Sendable {
    case option, command, control

    public var symbol: String {
        switch self {
        case .option: "⌥"
        case .command: "⌘"
        case .control: "⌃"
        }
    }

    /// For instructions, as in "Hold ⌥ and draw".
    public var name: String { self == .command ? "left ⌘" : symbol }

    /// For the menu.
    public var title: String {
        switch self {
        case .option: "⌥ Option"
        case .command: "⌘ Left Command"
        case .control: "⌃ Control"
        }
    }

    /// Either key counts, except for Command: the right one stays free for shortcuts.
    public var keyCodes: [UInt16] {
        switch self {
        case .option: [58, 61]
        case .command: [55]
        case .control: [59, 62]
        }
    }

    public static let allModifiers: [UInt16] = [54, 55, 56, 60, 58, 61, 59, 62]
}
