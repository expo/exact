// Imperative Contract resource waking (`refresh`) from Swift app code on any thread
// (LLP 1279 step 5c).

/// Thread-safe handle that wakes Contract resources owned by this library from any thread.
public struct Refresher: Sendable {
  private let shared: SharedState

  internal init(shared: SharedState) {
    self.shared = shared
  }

  /// Wakes one Contract resource whose source is `source` (if owned by this library).
  public func refresh(_ source: String) {
    shared.pushRefreshNames([source])
  }

  /// Wakes the named Contract resources owned by this library.
  public func refreshMany(_ sources: [String]) {
    shared.pushRefreshNames(sources)
  }

  /// Wakes every Contract resource owned by this library.
  public func refreshAll() {
    shared.pushRefreshAll()
  }
}

/// Returns a thread-safe `Refresher` handle for the current library opening.
public func refresher() throws -> Refresher {
  guard let runtime = currentRuntimeOnTurnThread() else {
    throw ExactError.code(
      "E_CONTEXT", "only the code of a source can do this, on the library's thread")
  }
  return Refresher(shared: runtime.shared)
}

/// Wakes one Contract resource whose source is `source` (if owned by this library).
public func refresh(_ source: String) throws {
  try refresher().refresh(source)
}

/// Wakes the named Contract resources owned by this library.
public func refreshMany(_ sources: [String]) throws {
  try refresher().refreshMany(sources)
}

/// Wakes every Contract resource owned by this library.
public func refreshAll() throws {
  try refresher().refreshAll()
}
