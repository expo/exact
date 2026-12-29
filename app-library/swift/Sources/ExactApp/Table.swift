// Shared tables held by Exact (LLP 1279 D4).
//
// `Table` is valid only during the turn that delivered it. It is `@unchecked Sendable` only so
// structured concurrency on the library's executor (`async let`, `TaskGroup`) can hold two
// concurrent `keep()` calls in the same turn; every access validates the turn thread and turn
// number before touching the underlying pointer.
// `Kept` is `Sendable` and remains valid on any thread until the last copy is released.

import CExactLibrary

/// A table that Exact holds for one turn. Read it in place during that turn, or `keep()` it for
/// longer.
public struct Table: @unchecked Sendable {
  internal let opening: UInt64
  internal let turn: UInt64
  internal let handle: UInt64
  internal let bytes: exact_bytes

  internal init(opening: UInt64, turn: UInt64, handle: UInt64, bytes: exact_bytes) {
    self.opening = opening
    self.turn = turn
    self.handle = handle
    self.bytes = bytes
  }

  /// Reads the table's bytes in place. Throws if the turn that brought it has ended, if the
  /// library is closing, or if called off the library's turn thread.
  public func read<T>(_ body: (UnsafeRawBufferPointer) throws -> T) throws -> T {
    _ = try validatedRuntime()
    let buffer =
      bytes.length == 0
      ? UnsafeRawBufferPointer(start: nil, count: 0)
      : UnsafeRawBufferPointer(start: bytes.data, count: bytes.length)
    return try body(buffer)
  }

  /// Asks Exact in this turn to hold the table for longer. The answer arrives in a later turn.
  /// Throws immediately if the turn that brought the table has already ended.
  public func keep() async throws -> Kept {
    let runtime = try validatedRuntime()
    return try await runtime.keep(handle: handle, bytes: bytes)
  }

  private func validatedRuntime() throws -> Runtime {
    guard let runtime = currentRuntimeOnTurnThread(),
      runtime.opening == opening,
      runtime.turn == turn
    else {
      throw ExactError.code("E_TABLE", "this table was good for an earlier turn; keep it")
    }
    return runtime
  }
}

/// A kept table that any thread can read in place. The library does not finish closing before the
/// last copy is gone.
public struct Kept: Sendable {
  private let hold: Hold

  internal init(hold: Hold) {
    self.hold = hold
  }

  public var count: Int {
    hold.length
  }

  public func withUnsafeBytes<T>(_ body: (UnsafeRawBufferPointer) throws -> T) rethrows -> T {
    try withExtendedLifetime(hold) {
      let buffer =
        hold.length == 0
        ? UnsafeRawBufferPointer(start: nil, count: 0)
        : UnsafeRawBufferPointer(start: hold.data, count: hold.length)
      return try body(buffer)
    }
  }
}
