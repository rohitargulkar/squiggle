import Foundation

/// Waits for `start` to call back, or returns nil once `seconds` have passed.
@MainActor func firstAnswer<T: Sendable>(
    within seconds: Double, _ start: (@escaping @Sendable (T) -> Void) -> Void
) async -> T? {
    await withCheckedContinuation { continuation in
        let once = Once(continuation)
        start { answer in DispatchQueue.main.async { once.finish(answer) } }
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { once.finish(nil) }
    }
}

@MainActor private final class Once<T: Sendable> {
    private var continuation: CheckedContinuation<T?, Never>?
    init(_ continuation: CheckedContinuation<T?, Never>) { self.continuation = continuation }
    func finish(_ answer: T?) {
        continuation?.resume(returning: answer)
        continuation = nil
    }
}
