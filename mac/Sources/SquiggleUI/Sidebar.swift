import SwiftUI
import SquiggleCore

struct Sidebar: View {
    @ObservedObject var model: AppModel
    @Binding var page: SettingsView.Page?
    let onDelete: (SavedGesture) -> Void

    var body: some View {
        ScrollViewReader { list in
            sections.onChange(of: page) { withAnimation { list.scrollTo(page) } }
        }
        .safeAreaInset(edge: .bottom, spacing: 0) { footer }
    }

    private var sections: some View {
        List(selection: $page) {
            Section("Gestures") {
                ForEach(model.configuration.gestures) { gesture in
                    SidebarRow(title: gesture.displayName, detail: gesture.enabled ? gesture.summary : "Off",
                               thumbnail: .stroke(gesture.portrait), isOn: gesture.enabled)
                        .tag(SettingsView.Page.gesture(gesture.id))
                        .contextMenu {
                            Toggle("Turned on", isOn: model.binding(for: gesture).enabled)
                            Divider()
                            Button("Delete…") { onDelete(gesture) }
                        }
                }
                if page == .newGesture {
                    SidebarRow(title: "New gesture", detail: "Not saved yet",
                               thumbnail: .stroke(model.recordedStroke ?? []), isOn: true)
                        .tag(SettingsView.Page.newGesture)
                }
            }
            Section("Trackpad") {
                SidebarRow(title: "Volume edge", detail: edge.enabled ? "Slide to change volume" : "Off",
                           thumbnail: .edge(edge.width / model.padSize.x), isOn: edge.enabled)
                    .tag(SettingsView.Page.edge)
                SidebarRow(title: "Video dial", detail: model.configuration.isDialEnabled ? "Circle to skip in videos" : "Off",
                           thumbnail: .stroke(DialDetail.spiral), isOn: model.configuration.isDialEnabled)
                    .tag(SettingsView.Page.dial)
            }
        }
        .listStyle(.sidebar)
        .onDeleteCommand {
            if case .gesture(let id) = page, let gesture = model.configuration.gestures.first(where: { $0.id == id }) {
                onDelete(gesture)
            }
        }
    }

    private var edge: EdgeSettings { model.configuration.edge }

    private var footer: some View {
        VStack(spacing: 8) {
            if model.isPaused {
                HStack {
                    Label("Paused", systemImage: "pause.circle.fill").foregroundStyle(.secondary)
                    Spacer()
                    Button("Resume") { model.isPaused = false }.controlSize(.small)
                }
            }
            HStack {
                Button { page = .newGesture } label: { Label("New gesture", systemImage: "plus") }
                    .buttonStyle(.borderless)
                    .keyboardShortcut("n")
                    .disabled(page == .newGesture)
                Spacer()
                Menu {
                    Toggle("Pause gestures", isOn: $model.isPaused)
                    Picker("Hold to draw", selection: $model.configuration.hotkey) {
                        ForEach(Hotkey.allCases, id: \.self) { Text($0.title).tag($0) }
                    }
                    Toggle("Show mini trackpad while holding \(model.configuration.hotkey.symbol)", isOn: $model.configuration.showsMiniPad)
                    Toggle("Open at login", isOn: opensAtLogin)
                } label: {
                    Label("Options", systemImage: "gearshape")
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .labelStyle(.iconOnly)
                .fixedSize()
                .help("Pause, key, mini trackpad and login options")
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
    }

    /// Set first so the switch moves at once; the shell can put it back if macOS says no.
    private var opensAtLogin: Binding<Bool> {
        Binding { model.opensAtLogin } set: {
            model.opensAtLogin = $0
            model.setOpensAtLogin($0)
        }
    }
}

private struct SidebarRow: View {
    let title: String
    let detail: String
    let thumbnail: PadThumbnail.Content
    let isOn: Bool

    var body: some View {
        HStack(spacing: 10) {
            PadThumbnail(content: thumbnail).opacity(isOn ? 1 : 0.45)
            VStack(alignment: .leading, spacing: 1) {
                Text(title).foregroundStyle(isOn ? .primary : .secondary).lineLimit(1)
                Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
        }
        .padding(.vertical, 1)
        .accessibilityElement(children: .combine)
    }
}
