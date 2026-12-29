import Foundation

enum ShortcutsTool {
    static func run(_ arguments: [String]) async -> (status: Int32, output: String) {
        await CommandLineTool.run("/usr/bin/shortcuts", arguments)
    }
}

enum CommandLineTool {
    /// Runs a tool off the main thread.
    static func run(_ path: String, _ arguments: [String]) async -> (status: Int32, output: String) {
        await withCheckedContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                let process = Process(), pipe = Pipe()
                process.executableURL = URL(fileURLWithPath: path)
                process.arguments = arguments
                // `shortcuts run` waits for its input to end, so an inherited one could hang it.
                process.standardInput = FileHandle.nullDevice
                process.standardOutput = pipe
                process.standardError = FileHandle.nullDevice
                do { try process.run() } catch { return continuation.resume(returning: (-1, "")) }
                let output = pipe.fileHandleForReading.readDataToEndOfFile()
                process.waitUntilExit()
                continuation.resume(returning: (process.terminationStatus, String(decoding: output, as: UTF8.self)))
            }
        }
    }
}
