import AppKit
import CMultitouch
import IOKit
import SquiggleCore

/// Streams finger positions from every trackpad, wherever the user is on the Mac.
@MainActor
final class TrackpadMonitor {
    typealias DeviceID = UInt

    /// Called for every frame with the fingers currently touching, in millimetres, and the system uptime.
    var onFrame: (DeviceID, [Touch], Double) -> Void = { _, _, _ in }
    /// Called when trackpads appear, disappear or restart, with their sizes.
    var onDevicesChanged: ([DeviceID: Point]) -> Void = { _ in }

    private var devices: CFArray?
    /// The previous list stays alive because a late callback may still refer to it.
    private var retired: CFArray?
    private var isRunning = false
    private var notificationPort: IONotificationPortRef?

    func start() {
        guard !isRunning, let api = Multitouch.shared else { return }
        isRunning = true
        Self.current = self
        watchForDevices()
        connect(api)
    }

    func stop() {
        guard isRunning, let api = Multitouch.shared else { return }
        isRunning = false
        disconnect(api)
    }

    /// Trackpads stop reporting after sleep, so they are reopened on wake.
    func restart() {
        guard isRunning, let api = Multitouch.shared else { return }
        disconnect(api)
        connect(api)
    }

    var isAvailable: Bool { Multitouch.shared != nil }

    private func connect(_ api: Multitouch) {
        guard let list = api.createList()?.takeRetainedValue() else { return }
        devices = list
        var sizes: [DeviceID: Point] = [:]
        for device in pointers(in: list) {
            var width: Int32 = 0, height: Int32 = 0
            _ = api.dimensions(device, &width, &height)
            // A Magic Mouse also reports touches, but its surface is taller than it is wide.
            guard width > height, height > 0 else { continue }
            let size = Point(Double(width) / 100, Double(height) / 100)
            let id = DeviceID(bitPattern: device)
            sizes[id] = size
            TouchFrames.setSize(size, for: id)
            api.register(device, touchCallback)
            _ = api.start(device, 0)
        }
        onDevicesChanged(sizes)
    }

    private func disconnect(_ api: Multitouch) {
        guard let devices else { return }
        for device in pointers(in: devices) {
            api.unregister(device, touchCallback)
            _ = api.stop(device)
        }
        retired = devices
        self.devices = nil
        onDevicesChanged([:])
    }

    private func pointers(in list: CFArray) -> [MTDeviceRef] {
        (0..<CFArrayGetCount(list)).compactMap { CFArrayGetValueAtIndex(list, $0).map { MTDeviceRef(mutating: $0) } }
    }

    // MARK: Plugging and unplugging

    private func watchForDevices() {
        guard notificationPort == nil, let port = IONotificationPortCreate(kIOMainPortDefault) else { return }
        notificationPort = port
        IONotificationPortSetDispatchQueue(port, .main)
        for event in [kIOFirstMatchNotification, kIOTerminatedNotification] {
            var iterator: io_iterator_t = 0
            let result = IOServiceAddMatchingNotification(port, event, IOServiceMatching("AppleMultitouchDevice"), { _, iterator in
                TrackpadMonitor.drain(iterator)
                MainActor.assumeIsolated { TrackpadMonitor.current?.devicesChanged() }
            }, nil, &iterator)
            // Draining arms the notification and skips devices that are already connected.
            if result == KERN_SUCCESS { Self.drain(iterator) }
        }
    }

    private var pendingRestart: DispatchWorkItem?

    /// New hardware needs a moment before it can be opened, and events arrive in bursts.
    func devicesChanged() {
        pendingRestart?.cancel()
        let work = DispatchWorkItem { [weak self] in MainActor.assumeIsolated { self?.restart() } }
        pendingRestart = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 1, execute: work)
    }

    nonisolated private static func drain(_ iterator: io_iterator_t) {
        while case let service = IOIteratorNext(iterator), service != 0 { IOObjectRelease(service) }
    }

    fileprivate static weak var current: TrackpadMonitor?
}

/// Device sizes, readable from the framework's callback thread.
private enum TouchFrames {
    private static let lock = NSLock()
    nonisolated(unsafe) private static var sizes: [UInt: Point] = [:]

    static func setSize(_ size: Point, for id: UInt) { lock.withLock { sizes[id] = size } }
    static func size(for id: UInt) -> Point? { lock.withLock { sizes[id] } }
}

/// Runs on the framework's own thread, so it only copies values and hands them to the main thread.
private let touchCallback: MTFrameCallback = { device, touches, count, _, _ in
    guard let device else { return 0 }
    let time = ProcessInfo.processInfo.systemUptime
    let id = UInt(bitPattern: device)
    guard let size = TouchFrames.size(for: id) else { return 0 }
    var active: [Touch] = []
    if let touches {
        for i in 0..<Int(count) {
            let touch = touches[i]
            let (x, y) = (Double(touch.normalized.position.x), Double(touch.normalized.position.y))
            // 3 and 4 are fingers in contact. Other states are hovering or lifting off.
            guard touch.state == 3 || touch.state == 4, (-0.05...1.05).contains(x), (-0.05...1.05).contains(y) else { continue }
            active.append(Touch(id: Int(touch.identifier), position: Point(x * size.x, y * size.y)))
        }
    }
    DispatchQueue.main.async {
        MainActor.assumeIsolated { TrackpadMonitor.current?.onFrame(id, active, time) }
    }
    return 0
}

private struct Multitouch {
    let createList: MTDeviceCreateListFn
    let register, unregister: MTRegisterFn
    let start: MTStartFn
    let stop: MTStopFn
    let dimensions: MTDimensionsFn

    /// nil if a future macOS removes the framework or any function used here.
    @MainActor static let shared: Multitouch? = {
        let path = "/System/Library/PrivateFrameworks/MultitouchSupport.framework/MultitouchSupport"
        guard let library = dlopen(path, RTLD_NOW),
              let list = dlsym(library, "MTDeviceCreateList"),
              let register = dlsym(library, "MTRegisterContactFrameCallback"),
              let unregister = dlsym(library, "MTUnregisterContactFrameCallback"),
              let start = dlsym(library, "MTDeviceStart"),
              let stop = dlsym(library, "MTDeviceStop"),
              let dimensions = dlsym(library, "MTDeviceGetSensorSurfaceDimensions") else { return nil }
        return Multitouch(createList: unsafeBitCast(list, to: MTDeviceCreateListFn.self),
                          register: unsafeBitCast(register, to: MTRegisterFn.self),
                          unregister: unsafeBitCast(unregister, to: MTRegisterFn.self),
                          start: unsafeBitCast(start, to: MTStartFn.self),
                          stop: unsafeBitCast(stop, to: MTStopFn.self),
                          dimensions: unsafeBitCast(dimensions, to: MTDimensionsFn.self))
    }()
}
