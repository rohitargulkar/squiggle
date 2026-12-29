import SwiftUI
import SquiggleCore

/// In recent SDKs `@State` is a macro whose plugin only ships with Xcode. The property wrapper
/// behind it is still there, and naming it directly lets the Command Line Tools build this.
typealias ViewState<Value> = SwiftUI.State<Value>

/// SwiftUI has its own `Gesture`.
typealias SavedGesture = SquiggleCore.Gesture
