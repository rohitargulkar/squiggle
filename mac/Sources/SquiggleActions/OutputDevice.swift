import AudioToolbox

/// A sound output, and the same volume and mute controls the menu bar uses.
struct OutputDevice: Equatable {
    let id: AudioObjectID

    /// Looked up each time, so it follows the user switching outputs.
    static var current: OutputDevice? {
        let system = OutputDevice(id: AudioObjectID(kAudioObjectSystemObject))
        let id = system.read(kAudioHardwarePropertyDefaultOutputDevice, kAudioObjectPropertyScopeGlobal, AudioObjectID(0))
        return id.flatMap { $0 == kAudioObjectUnknown ? nil : OutputDevice(id: $0) }
    }

    var name: String {
        let name = read(kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal, nil as Unmanaged<CFString>?)
        return name??.takeRetainedValue() as String? ?? "This output"
    }

    /// Nil when the Mac can't change it, as with many HDMI and DisplayPort monitors.
    var volume: Double? {
        guard canWrite(kAudioHardwareServiceDeviceProperty_VirtualMainVolume) else { return nil }
        return read(kAudioHardwareServiceDeviceProperty_VirtualMainVolume, kAudioDevicePropertyScopeOutput, Float32(0)).map(Double.init)
    }

    /// Takes about 5 ms when the volume changes. Use `VolumeWriter` for a stream of changes.
    @discardableResult func setVolume(_ volume: Double) -> Bool {
        write(kAudioHardwareServiceDeviceProperty_VirtualMainVolume, Float32(volume))
    }

    var isMuted: Bool? {
        read(kAudioDevicePropertyMute, kAudioDevicePropertyScopeOutput, UInt32(0)).map { $0 != 0 }
    }

    @discardableResult func setMuted(_ muted: Bool) -> Bool {
        write(kAudioDevicePropertyMute, UInt32(muted ? 1 : 0))
    }

    private func read<T: BitwiseCopyable>(_ selector: AudioObjectPropertySelector, _ scope: AudioObjectPropertyScope, _ initial: T) -> T? {
        var address = AudioObjectPropertyAddress(mSelector: selector, mScope: scope, mElement: kAudioObjectPropertyElementMain)
        guard AudioObjectHasProperty(id, &address) else { return nil }
        var value = initial, size = UInt32(MemoryLayout<T>.size)
        return AudioObjectGetPropertyData(id, &address, 0, nil, &size, &value) == noErr ? value : nil
    }

    private func write<T: BitwiseCopyable>(_ selector: AudioObjectPropertySelector, _ value: T) -> Bool {
        guard canWrite(selector) else { return false }
        var address = Self.output(selector), value = value
        return AudioObjectSetPropertyData(id, &address, 0, nil, UInt32(MemoryLayout<T>.size), &value) == noErr
    }

    private func canWrite(_ selector: AudioObjectPropertySelector) -> Bool {
        var address = Self.output(selector), settable = DarwinBoolean(false)
        return AudioObjectHasProperty(id, &address)
            && AudioObjectIsPropertySettable(id, &address, &settable) == noErr && settable.boolValue
    }

    private static func output(_ selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
        AudioObjectPropertyAddress(mSelector: selector, mScope: kAudioDevicePropertyScopeOutput,
                                   mElement: kAudioObjectPropertyElementMain)
    }
}

/// Sets the volume in the background, so a slide doesn't hold up the main thread.
/// If changes arrive faster than the device takes them, only the newest is written.
final class VolumeWriter: @unchecked Sendable {
    private let queue = DispatchQueue(label: "Squiggle.volume", qos: .userInteractive)
    private let lock = NSLock()
    private var waiting: (device: OutputDevice, volume: Double)?

    func write(_ volume: Double, to device: OutputDevice) {
        lock.withLock {
            if waiting == nil { queue.async { self.writeNewest() } }
            waiting = (device, volume)
        }
    }

    /// Waits until the newest volume has been written.
    func finish() { queue.sync {} }

    private func writeNewest() {
        let newest = lock.withLock { defer { waiting = nil }; return waiting }
        if let newest { newest.device.setVolume(newest.volume) }
    }
}
