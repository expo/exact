import Foundation

/// What a field holds and has selected.
struct FieldReading: Equatable {
  let generation: UInt32
  let text: String
  let range: NSRange
}

/// Answers a `setSelectionRange` that names an action with `then=`, once (LLP 1258.001 D3.3).
@MainActor enum SelectionResult {
  /// `read` returns nil while the field cannot hold a selection. `post` returns false while the
  /// host cannot deliver the answer.
  static func answer(
    _ outcome: String, _ read: @escaping @MainActor () -> FieldReading?,
    _ post: @escaping @MainActor (String) -> Bool
  ) {
    guard outcome == "selected" else { return deliver({ outcome }, post) }
    let selected = read()
    deliver(
      {
        guard let selected, selected == read() else { return "unavailable" }
        return "selected \(selected.range.location) \(NSMaxRange(selected.range))"
      }, post)
  }

  /// The batch of commands ends first. The field is read again right before each attempt, so that
  /// an answer never speaks for a text or a selection that has gone.
  private static func deliver(
    _ value: @escaping @MainActor () -> String, _ post: @escaping @MainActor (String) -> Bool,
    after delay: DispatchTimeInterval = .milliseconds(0)
  ) {
    DispatchQueue.main.asyncAfter(deadline: .now() + delay) {
      if !post(value()) { deliver(value, post, after: .milliseconds(16)) }
    }
  }
}
