import AppKit
import SquiggleCore

/// Saves gestures to ~/Library/Application Support/Squiggle/gestures.json.
struct ConfigurationStore {
    let file = URL.applicationSupportDirectory.appending(path: "Squiggle/gestures.json")

    /// `isFirstRun` is true when nothing had been saved yet.
    func load() -> (configuration: Configuration, isFirstRun: Bool) {
        let starter = Configuration.starter(spotifyPath: Self.spotifyPath)
        guard let data = try? Data(contentsOf: file) else { return (starter, true) }
        if var saved = try? JSONDecoder().decode(Configuration.self, from: data) {
            saved.upgrade()
            return (saved, false)
        }
        // Keep an unreadable file so recorded gestures aren't lost when the starter set is saved.
        let backup = file.deletingLastPathComponent().appending(path: "gestures-unreadable-\(Int(Date().timeIntervalSince1970)).json")
        try? FileManager.default.moveItem(at: file, to: backup)
        NSLog("Squiggle: could not read saved gestures, kept them at %@", backup.path)
        return (starter, false)
    }

    func save(_ configuration: Configuration) {
        do {
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try JSONEncoder().encode(configuration).write(to: file, options: .atomic)
        } catch {
            NSLog("Squiggle: could not save gestures: %@", error.localizedDescription)
        }
    }

    private static var spotifyPath: String {
        NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.spotify.client")?.path ?? "/Applications/Spotify.app"
    }
}
