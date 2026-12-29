import SwiftUI
import SquiggleCore

enum RecordingPurpose: Equatable {
    case newGesture
    case example(of: UUID)
}

extension AppModel {
    func startRecording(for purpose: RecordingPurpose) {
        recordedStroke = nil
        recordingPurpose = purpose
        isRecording = true
    }

    /// Ends the recording if it is still for `purpose`. A view that is going away must not
    /// cancel a recording the next view has already started.
    func stopRecording(for purpose: RecordingPurpose) {
        if recordingPurpose == purpose { stopRecording() }
    }

    /// Gestures don't fire while recording, so every way out has to end up here.
    func stopRecording() {
        if isRecording { isRecording = false }
        if recordedStroke != nil { recordedStroke = nil }
        if recordingPurpose != nil { recordingPurpose = nil }
    }

    func binding(for gesture: SavedGesture) -> Binding<SavedGesture> {
        Binding {
            self.configuration.gestures.first { $0.id == gesture.id } ?? gesture
        } set: { changed in
            guard let index = self.configuration.gestures.firstIndex(where: { $0.id == gesture.id }) else { return }
            self.configuration.gestures[index] = changed
        }
    }

    func delete(_ gesture: SavedGesture) {
        configuration.gestures.removeAll { $0.id == gesture.id }
    }
}
