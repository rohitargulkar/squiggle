import Foundation

/// Sends play/skip commands to whichever app is the current player, through Apple's private MediaRemote
/// framework. Since macOS 15.4 apps can't read what is playing this way, but sending still works
/// (checked on 27.3) and needs no permission, unlike posting the media keys.
enum MediaRemote {
    enum Command: UInt32 { case pause = 1, togglePlayPause = 2, next = 4, previous = 5 }
    enum Outcome: Equatable { case accepted, noPlayer, refused, unavailable }

    private typealias Reply = @convention(block) (CFArray?) -> Void
    private typealias Send = @convention(c) (UInt32, CFDictionary?, DispatchQueue?, @escaping Reply) -> UInt8

    // The plain MRMediaRemoteSendCommand always returns true, even when nothing is playing.
    private static let send: Send? = {
        let path = "/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote"
        guard let library = dlopen(path, RTLD_LAZY),
              let symbol = dlsym(library, "MRMediaRemoteSendCommandWithReply") else { return nil }
        return unsafeBitCast(symbol, to: Send.self)
    }()

    @MainActor static func send(_ command: Command) async -> Outcome {
        guard let send else { return .unavailable }
        // One status per handler that got the command, 0 meaning success; empty when there is no player.
        let statuses: [Int]? = await firstAnswer(within: 1) { answer in
            _ = send(command.rawValue, nil, .main) { answer($0 as? [Int] ?? []) }
        }
        guard let statuses else { return .accepted } // Sent, but the player is slow to answer.
        if statuses.isEmpty { return .noPlayer }
        return statuses.contains(0) ? .accepted : .refused
    }
}
