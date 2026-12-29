import SwiftUI
import SquiggleCore

public struct SettingsView: View {
    enum Page: Hashable {
        case gesture(UUID)
        case newGesture
        case edge
        case dial
    }

    @ObservedObject private var model: AppModel
    @ViewState private var page: Page?
    @ViewState private var deleting: SavedGesture?
    @ViewState private var columns = NavigationSplitViewVisibility.all

    public init(model: AppModel) { self.init(model: model, page: nil) }

    init(model: AppModel, page: Page?) {
        self.model = model
        _page = ViewState(initialValue: page ?? Self.firstPage(of: model))
    }

    public var body: some View {
        NavigationSplitView(columnVisibility: $columns) {
            Sidebar(model: model, page: $page) { deleting = $0 }
                .navigationSplitViewColumnWidth(min: 200, ideal: 220, max: 300)
        } detail: {
            detail.frame(minWidth: 420)
        }
        .frame(minWidth: 660, idealWidth: 760, minHeight: 440, idealHeight: 520)
        // The window has no toolbar, so a sidebar dragged shut would have no button to bring it back.
        .onChange(of: columns) { columns = .all }
        .background(WindowCloseObserver(onClose: endRecording))
        .alert("Delete “\(deleting?.displayName ?? "")”?", isPresented: isDeleting, presenting: deleting) { gesture in
            Button("Delete", role: .destructive) { delete(gesture) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("Its drawings go too, and you can’t undo this.")
        }
    }

    @ViewBuilder private var detail: some View {
        switch page {
        case .gesture(let id):
            if let gesture = model.configuration.gestures.first(where: { $0.id == id }) {
                GestureDetail(model: model, gesture: model.binding(for: gesture)) { deleting = gesture }
                    .id(id)
            }
        case .newGesture:
            NewGesture(model: model) { gesture in
                model.configuration.gestures.append(gesture)
                page = .gesture(gesture.id)
            } onCancel: {
                page = Self.firstPage(of: model)
            }
        case .edge:
            EdgeDetail(model: model)
        case .dial:
            DialDetail(model: model)
        case nil:
            Text("Pick a gesture, or add one.").foregroundStyle(.secondary)
        }
    }

    private static func firstPage(of model: AppModel) -> Page {
        model.configuration.gestures.first.map { .gesture($0.id) } ?? .edge
    }

    private var isDeleting: Binding<Bool> {
        Binding { deleting != nil } set: { if !$0 { deleting = nil } }
    }

    private func delete(_ gesture: SavedGesture) {
        let gestures = model.configuration.gestures
        if page == .gesture(gesture.id), let index = gestures.firstIndex(where: { $0.id == gesture.id }) {
            let neighbour = gestures.indices.contains(index + 1) ? gestures[index + 1] : gestures.dropLast().last
            page = neighbour.map { .gesture($0.id) } ?? .edge
        }
        model.delete(gesture)
    }

    /// The window can be closed and shown again without SwiftUI ever saying that views disappeared.
    private func endRecording() {
        if page == .newGesture { page = Self.firstPage(of: model) }
        model.stopRecording()
    }
}
