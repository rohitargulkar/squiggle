import SwiftUI
import SquiggleCore

/// Apps in which a gesture does something other than usual.
struct AppActionsSection: View {
    @ObservedObject var model: AppModel
    @Binding var gesture: SavedGesture

    var body: some View {
        Section {
            LabeledContent {
                Button("Add an app…", action: add)
            } label: {
                Text("In certain apps")
                Text("Make this drawing do something else while an app is in front.")
            }
            if gesture.appActions.contains(where: \.action.needsKeyAccess) { KeyAccessRow(model: model) }
        }
        ForEach(gesture.appActions) { item in
            Section {
                ActionEditor(model: model, action: action(for: item), isForOneApp: true)
            } header: {
                HStack(spacing: 6) {
                    Image(nsImage: NSWorkspace.shared.icon(forFile: item.path))
                        .resizable().frame(width: 18, height: 18)
                        .accessibilityHidden(true)
                    Text("In \(Action.appName(item.path))")
                    if let title = item.title { Text(title).foregroundStyle(.secondary).fontWeight(.regular) }
                    Spacer()
                    Button("Remove") { gesture.appActions.removeAll { $0.id == item.id } }
                        .controlSize(.small)
                        .accessibilityLabel("Remove \(Action.appName(item.path))")
                }
            }
        }
    }

    /// Looks the app up each time, so a row on its way out can't write to the wrong one.
    private func action(for item: AppAction) -> Binding<Action> {
        Binding { gesture.appActions.first { $0.id == item.id }?.action ?? item.action } set: { changed in
            guard let index = gesture.appActions.firstIndex(where: { $0.id == item.id }),
                  gesture.appActions[index].action != changed else { return }
            gesture.appActions[index].action = changed
            // The name described the old action.
            gesture.appActions[index].title = nil
        }
    }

    private func add() {
        chooseApp(message: "Choose an app where this drawing should do something else.") { url in
            guard let bundleID = Bundle(url: url)?.bundleIdentifier,
                  !gesture.appActions.contains(where: { $0.bundleID == bundleID }) else { return }
            gesture.appActions.append(AppAction(bundleID: bundleID, path: url.path, action: .keystroke(nil)))
        }
    }
}
