import AppKit
import SwiftUI

private struct FocusedUndo: View {
  @ObservedObject var state: ActionState
  @State private var held = false
  @FocusState private var focused: Bool

  var body: some View {
    UndoControl(state: state)
      .focused($focused)
      .onChange(of: focused) { if !focused { held = false } }
      .onChange(of: state.fire == nil) { held = false }
      .onKeyPress(.space, phases: [.down, .repeat, .up]) { press in
        if press.phase == .down { held = state.fire != nil }
        if press.phase == .up { held = false }
        if held { state.fire?() }
        return .handled
      }
  }
}

@MainActor func makeHost(_ state: ActionState) -> NSView {
  NSHostingView(rootView: FocusedUndo(state: state))
}
