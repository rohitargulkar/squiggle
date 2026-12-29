import AppKit
import Combine
import ServiceManagement
import SquiggleActions
import SquiggleCore
import SquiggleUI
import SwiftUI

@main
@MainActor
final class SquiggleApp: NSObject, NSApplicationDelegate, NSMenuDelegate, NSWindowDelegate {
    private let store = ConfigurationStore()
    private var model: AppModel!
    private var controller: GestureController!
    private var statusItem: NSStatusItem!
    private var window: NSWindow?
    private var subscriptions: Set<AnyCancellable> = []

    static func main() {
        let app = NSApplication.shared
        let delegate = SquiggleApp()
        app.delegate = delegate
        app.setActivationPolicy(.accessory)
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let (configuration, isFirstRun) = store.load()
        model = AppModel(configuration: configuration)
        controller = GestureController(model: model, runner: ActionRunner())
        connectModel()
        buildMenus()
        refreshPermissions()

        guard controller.isSupported else { return showUnsupported() }
        // The first value arrives on subscribing, which starts the trackpad.
        model.$isPaused.removeDuplicates().sink { [weak self] paused in
            self?.controller.setRunning(!paused)
            self?.statusItem.button?.appearsDisabled = paused
        }.store(in: &subscriptions)

        if isFirstRun {
            store.save(configuration)
            showSettings()
        }
    }

    private func connectModel() {
        model.onConfigurationChange = { [weak self] in self?.controller.configurationChanged($0) }
        // Dragging a slider or typing a name changes the settings many times a second.
        model.$configuration.dropFirst().debounce(for: .milliseconds(400), scheduler: RunLoop.main)
            .sink { [weak self] in self?.store.save($0) }.store(in: &subscriptions)
        model.perform = { [weak self] in self?.controller.perform($0) }
        model.requestKeyAccess = { ActionRunner.requestKeyAccess() }
        model.loadShortcutNames = { await ActionRunner.shortcutNames() }
        model.setOpensAtLogin = { [weak self] in self?.setOpensAtLogin($0) }
    }

    func applicationWillTerminate(_ notification: Notification) {
        if let model { store.save(model.configuration) }
    }

    /// Opening the app again from Finder or Spotlight shows its settings.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        showSettings()
        return true
    }

    /// The user may have just come back from granting access in System Settings.
    func applicationDidBecomeActive(_ notification: Notification) { refreshPermissions() }

    private func refreshPermissions() {
        model?.canSendKeys = ActionRunner.canSendKeys
        model?.opensAtLogin = SMAppService.mainApp.status == .enabled
    }

    private func setOpensAtLogin(_ enabled: Bool) {
        do {
            if enabled { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
        } catch {
            NSAlert(error: error).runModal()
        }
        model.opensAtLogin = SMAppService.mainApp.status == .enabled
    }

    // MARK: Menus

    private func buildMenus() {
        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        statusItem.button?.image = NSImage(systemSymbolName: "scribble.variable", accessibilityDescription: "Squiggle")
        let menu = NSMenu()
        menu.delegate = self
        statusItem.menu = menu

        // Without a main menu, copy, paste and close don't work in the settings window.
        let main = NSMenu()
        let app = NSMenu()
        app.addItem(withTitle: "Quit Squiggle", action: #selector(NSApplication.terminate), keyEquivalent: "q")
        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Undo", action: Selector(("undo:")), keyEquivalent: "z")
        edit.addItem(withTitle: "Redo", action: Selector(("redo:")), keyEquivalent: "Z")
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste), keyEquivalent: "v")
        edit.addItem(withTitle: "Select all", action: #selector(NSText.selectAll), keyEquivalent: "a")
        let file = NSMenu(title: "Window")
        file.addItem(withTitle: "Close", action: #selector(NSWindow.performClose), keyEquivalent: "w")
        for submenu in [app, edit, file] {
            let item = NSMenuItem()
            item.submenu = submenu
            main.addItem(item)
        }
        NSApp.mainMenu = main
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        add("Settings…", #selector(showSettings), key: ",", to: menu)
        add(model.isPaused ? "Resume gestures" : "Pause gestures", #selector(togglePause), to: menu)
        menu.addItem(.separator())
        menu.addItem(withTitle: "Quit Squiggle", action: #selector(NSApplication.terminate), keyEquivalent: "q")
    }

    private func add(_ title: String, _ action: Selector, key: String = "", to menu: NSMenu) {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
        item.target = self
        menu.addItem(item)
    }

    @objc private func togglePause() { model.isPaused.toggle() }

    // MARK: Settings window

    @objc private func showSettings() {
        if window == nil {
            let created = NSWindow(contentViewController: NSHostingController(rootView: SettingsView(model: model)))
            created.title = "Squiggle"
            created.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
            created.setContentSize(NSSize(width: 760, height: 520))
            created.isReleasedWhenClosed = false
            created.delegate = self
            created.center()
            window = created
        }
        refreshPermissions()
        controller.showsLiveInk = true
        NSApp.activate()
        window?.makeKeyAndOrderFront(nil)
    }

    /// Dropping the window also ends any recording, which would otherwise keep gestures from firing.
    func windowWillClose(_ notification: Notification) {
        controller.showsLiveInk = false
        model.isRecording = false
        model.recordedStroke = nil
        model.lastAttempt = nil
        window = nil
    }

    private func showUnsupported() {
        let alert = NSAlert()
        alert.messageText = "Squiggle can't read this trackpad"
        alert.informativeText = "This version of macOS no longer offers the finger tracking that Squiggle depends on."
        alert.runModal()
        NSApp.terminate(nil)
    }
}
