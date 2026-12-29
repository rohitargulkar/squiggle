import SwiftUI
import UniformTypeIdentifiers
import SquiggleCore

/// Form rows for choosing an action and filling in what it needs.
struct ActionEditor: View {
    @ObservedObject var model: AppModel
    @Binding var action: Action
    /// Whether this is what happens in one particular app. The section around it handles permission then.
    var isForOneApp = false
    /// Keeps what was filled in for each kind, so switching back and forth loses nothing.
    @ViewState private var filledIn: [ActionKind: Action] = [:]

    var body: some View {
        LabeledContent("Action") {
            HStack {
                Picker("Action", selection: kind) {
                    ForEach(ActionKind.groups, id: \.self) { group in
                        if group != ActionKind.groups.first { Divider() }
                        ForEach(group) { Label($0.title, systemImage: $0.symbol).tag($0) }
                    }
                }
                .labelsHidden()
                .fixedSize()
                // Keys and text would land in this window, and ⌘W would close it.
                if !isForOneApp, !action.needsKeyAccess, action != .nothing {
                    Button("Try it") { model.perform(action) }
                        .disabled(!action.isComplete)
                        .help("Run this action now")
                }
            }
        }
        switch action {
        case .openApp(let path): AppRow(path: path) { action = .openApp(path: $0) }
        case .openURL(let address): AddressRow(address: address) { action = .openURL($0) }
        case .runShortcut(let name): ShortcutRow(model: model, name: name) { action = .runShortcut($0) }
        case .keystroke(let combo):
            KeysRow(model: model, combo: combo) { action = .keystroke($0) }
            if !isForOneApp { KeyAccessRow(model: model) }
        case .typeText(let text):
            TextRow(text: text, hotkey: model.configuration.hotkey) { action = .typeText($0) }
            if !isForOneApp { KeyAccessRow(model: model) }
        default: EmptyView()
        }
    }

    private var kind: Binding<ActionKind> {
        Binding { action.kind } set: { kind in
            filledIn[action.kind] = action
            action = filledIn[kind] ?? kind.blank
        }
    }
}

private struct AppRow: View {
    let path: String
    let onChoose: (String) -> Void

    var body: some View {
        LabeledContent("App") {
            HStack {
                if !path.isEmpty {
                    if FileManager.default.fileExists(atPath: path) {
                        Image(nsImage: NSWorkspace.shared.icon(forFile: path))
                            .resizable().frame(width: 20, height: 20)
                            .accessibilityHidden(true)
                        Text(Action.appName(path)).lineLimit(1)
                    } else {
                        Label("\(Action.appName(path)) isn’t installed here", systemImage: "exclamationmark.triangle.fill")
                            .symbolRenderingMode(.multicolor)
                    }
                }
                Button("Choose…", action: choose)
            }
        }
    }

    private func choose() { chooseApp(message: "Choose the app to open.") { onChoose($0.path) } }
}

@MainActor
func chooseApp(message: String, onChoose: @escaping (URL) -> Void) {
    let panel = NSOpenPanel()
    panel.directoryURL = URL(fileURLWithPath: "/Applications")
    panel.allowedContentTypes = [.application]
    panel.message = message
    panel.prompt = "Choose"
    let finish = { (response: NSApplication.ModalResponse) in
        if response == .OK, let url = panel.url { onChoose(url) }
    }
    if let window = NSApp.keyWindow {
        panel.beginSheetModal(for: window, completionHandler: finish)
    } else {
        panel.begin(completionHandler: finish)
    }
}

private struct AddressRow: View {
    let address: String
    let onChange: (String) -> Void
    @ViewState private var typed = ""
    @FocusState private var isFocused: Bool

    var body: some View {
        TextField("Address", text: $typed, prompt: Text(verbatim: "example.com"))
            .focused($isFocused)
            .autocorrectionDisabled()
            .onAppear { typed = address }
            .onChange(of: typed) {
                let complete = Action.completeAddress(typed)
                if complete != address { onChange(complete) }
            }
            .onChange(of: isFocused) { if !isFocused { typed = address } }
            .onSubmit { typed = address }
    }
}

private struct ShortcutRow: View {
    let model: AppModel
    let name: String
    let onChoose: (String) -> Void
    @ViewState private var names: [String]?

    var body: some View {
        LabeledContent("Shortcut") {
            if let names, !names.isEmpty || !name.isEmpty {
                Picker("Shortcut", selection: Binding(get: { name }, set: onChoose)) {
                    if name.isEmpty { Text("Choose…").tag("") }
                    if !name.isEmpty, !names.contains(name) { Text("\(name) (not found)").tag(name) }
                    ForEach(names, id: \.self) { Text($0).tag($0) }
                }
                .labelsHidden()
                .fixedSize()
            } else if names != nil {
                Text("Make one in the Shortcuts app first.").foregroundStyle(.secondary)
            } else {
                ProgressView().controlSize(.small).accessibilityLabel("Loading shortcuts")
            }
        }
        .task { names = await model.loadShortcutNames().sorted { $0.localizedStandardCompare($1) == .orderedAscending } }
    }
}

private struct KeysRow: View {
    @ObservedObject var model: AppModel
    let combo: KeyCombo?
    let onRecord: (KeyCombo) -> Void
    @StateObject private var recorder = KeyRecorder()

    var body: some View {
        LabeledContent("Keys") {
            HStack {
                if recorder.isListening {
                    Text("Press Esc to cancel").foregroundStyle(.secondary)
                }
                Button { recorder.toggle(onCapture: onRecord) } label: {
                    Text(recorder.isListening ? "Press the keys…" : combo?.label ?? "Record keys…")
                        .frame(minWidth: 90)
                }
                .tint(recorder.isListening ? .accentColor : nil)
                .accessibilityLabel(recorder.isListening ? "Listening for keys" : "Keys to press: \(combo?.label ?? "none")")
                .accessibilityHint("Records the next key press")
            }
        }
        .onDisappear { recorder.stop() }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didResignKeyNotification)) { _ in recorder.stop() }
    }
}

private struct TextRow: View {
    let text: String
    let hotkey: Hotkey
    let onChange: (String) -> Void

    var body: some View {
        LabeledContent {
            TextField("Text", text: Binding(get: { text }, set: onChange), prompt: Text("Your email or a link"))
                .labelsHidden()
        } label: {
            Text("Text")
            Text("Typed where your cursor is once you let go of \(hotkey.symbol). It’s saved unencrypted, so don’t use it for passwords.")
        }
    }
}

/// Shown until macOS lets Squiggle press keys.
struct KeyAccessRow: View {
    @ObservedObject var model: AppModel

    var body: some View {
        if !model.canSendKeys {
            LabeledContent {
                Button("Allow…") { model.requestKeyAccess() }
            } label: {
                Label("macOS needs your permission before Squiggle can press keys.", systemImage: "lock.fill")
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}
