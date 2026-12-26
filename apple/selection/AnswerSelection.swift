import UIKit

extension SessionView {
  // The parameters are concrete so that this overload outranks the stub of FieldRangeUIKit.
  func answerSelection(_ ticket: UInt32, _ id: UInt32, _ outcome: String) {
    let read = { @MainActor [weak self] () -> FieldReading? in
      guard let self, let generation = self.snapshot?.node(id)?.generation,
        let field = self.views[id] as? any TextInputView, field.isFirstResponder,
        field.markedTextRange == nil, let range = field.textInputSelection
      else { return nil }
      return FieldReading(generation: generation, text: field.textInputText, range: range)
    }
    SelectionResult.answer(outcome, read) { [weak self] value in
      guard let self, self.session != nil else { return true }
      guard let scene = self.snapshot, let root = scene.order.first,
        let target = scene.nativeTarget(root)
      else { return false }
      return self.nativeInput(
        target, .revealend, request: UInt64(ticket), value: value, reportError: false)
    }
  }
}
