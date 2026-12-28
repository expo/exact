import ExactAppModules

final class AnswerFieldModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [AnswerField.tag: AnswerField.factory { _, events in AnswerField(events: events) }]
  }
}

// A shape update can carry the previous value or acknowledge just the first of several edits.
struct Edits {
  private var previous: String?
  private var pending = [String]()

  mutating func sent(_ text: String) {
    pending.append(text)
  }

  mutating func accept(_ value: String, current: String) -> Bool {
    guard value != previous else { return false }
    previous = value
    // Typing and then deleting a character can produce the same value twice.
    if let index = pending.firstIndex(of: value) {
      pending.removeFirst(index + 1)
      return false
    }
    pending.removeAll()
    return value != current
  }
}
