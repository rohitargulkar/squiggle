import AppKit
import AVFoundation
import MediaPlayer

/// The other half of the checks: a background-only app that plays silence, registers as the current
/// player and writes each media command it receives to a log beside its bundle.
enum SilentPlayer {
    static let bundleID = "dev.squiggle.silent-player"

    /// Wraps this executable in a bundle, since media commands and app launching both need one.
    static func makeApp(in folder: URL) throws -> URL {
        let app = folder.appendingPathComponent("Silent Player.app")
        let contents = app.appendingPathComponent("Contents")
        let binaries = contents.appendingPathComponent("MacOS")
        try FileManager.default.createDirectory(at: binaries, withIntermediateDirectories: true)
        try FileManager.default.copyItem(at: Bundle.main.executableURL!, to: binaries.appendingPathComponent("player"))
        let info: [String: Any] = ["CFBundleIdentifier": bundleID, "CFBundleName": "Silent Player",
                                   "CFBundleExecutable": "player", "CFBundlePackageType": "APPL",
                                   "LSBackgroundOnly": true] // can never take focus from the user
        try PropertyListSerialization.data(fromPropertyList: info, format: .xml, options: 0)
            .write(to: contents.appendingPathComponent("Info.plist"))
        return app
    }

    static func log(for app: URL) -> URL { app.deletingLastPathComponent().appendingPathComponent("log.txt") }

    @MainActor static func run() throws -> Never {
        let url = log(for: Bundle.main.bundleURL)
        try Data().write(to: url)
        let log = try FileHandle(forWritingTo: url)

        let format = AVAudioFormat(standardFormatWithSampleRate: 48_000, channels: 2)!
        let engine = AVAudioEngine()
        let silence = AVAudioSourceNode(format: format) { isSilence, _, _, buffers in
            for buffer in UnsafeMutableAudioBufferListPointer(buffers) { memset(buffer.mData!, 0, Int(buffer.mDataByteSize)) }
            isSilence.pointee = true
            return noErr
        }
        engine.attach(silence)
        engine.connect(silence, to: engine.mainMixerNode, format: format)
        try engine.start()

        let center = MPRemoteCommandCenter.shared()
        for (name, command) in [("pause", center.pauseCommand), ("toggle", center.togglePlayPauseCommand),
                                ("next", center.nextTrackCommand), ("previous", center.previousTrackCommand)] {
            command.addTarget { _ in
                log.write(Data("\(name)\n".utf8))
                return .success
            }
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = [MPMediaItemPropertyTitle: "Squiggle check (silent)",
                                                           MPNowPlayingInfoPropertyPlaybackRate: 1.0]
        MPNowPlayingInfoCenter.default().playbackState = .playing

        // In case the checks die without stopping it.
        DispatchQueue.main.asyncAfter(deadline: .now() + 20) { exit(0) }
        NSApplication.shared.run()
        exit(0)
    }
}
