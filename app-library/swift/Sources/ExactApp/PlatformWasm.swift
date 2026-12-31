// Single-threaded WebAssembly (`wasm32-unknown-wasip1`) primitives for `ExactApp` (LLP 1279 D6).

#if os(WASI) || arch(wasm32)

  #if canImport(WASILibc)
    import WASILibc
  #endif

  internal let exactIsWasm = true

  internal final class ExactMutex: @unchecked Sendable {
    init() {}
    func lock() {}
    func unlock() {}
    func withLock<T>(_ body: () throws -> T) rethrows -> T { try body() }
  }

  internal final class ExactCondVar: @unchecked Sendable {
    init() {}
    func wait(_ mutex: ExactMutex) {}
    func timedWait(_ mutex: ExactMutex, seconds: Int) -> Bool { true }
    func signal() {}
    func broadcast() {}
  }

  @_spi(ExactTesting)
  public final class ExactLockedBox<Value>: @unchecked Sendable {
    private var value: Value

    @_spi(ExactTesting)
    public init(_ initial: Value) {
      self.value = initial
    }

    @_spi(ExactTesting)
    public func withLock<T>(_ body: (inout Value) throws -> T) rethrows -> T {
      try body(&value)
    }
  }

  internal struct ExactThreadHandle: @unchecked Sendable {}

  @_spi(ExactTesting)
  public func exactCurrentThreadID() -> UInt64 { 1 }

  internal func exactSelfThread() -> ExactThreadHandle { ExactThreadHandle() }

  internal func exactThreadsEqual(_ a: ExactThreadHandle, _ b: ExactThreadHandle) -> Bool { true }

  internal func exactYieldThread() {}

  internal func exactSpawnThread(_ body: @escaping @Sendable () -> Void) throws
    -> ExactThreadHandle
  {
    throw ExactError.code("E_UNSUPPORTED", "WebAssembly does not support OS threads")
  }

  internal func exactJoinThread(_ handle: ExactThreadHandle) {}

  internal func exactCloseFd(_ fd: Int32) {}

  internal func exactIsMainThread() -> Bool { false }

  internal func exactBytesEqual(
    _ lhs: UnsafeRawPointer,
    _ rhs: UnsafeRawPointer,
    count: Int
  ) -> Bool {
    let a = UnsafeRawBufferPointer(start: lhs, count: count)
    let b = UnsafeRawBufferPointer(start: rhs, count: count)
    for i in 0..<count {
      if a[i] != b[i] { return false }
    }
    return true
  }

  internal func exactWallTime() -> (secs: Int64, nanos: Int32) {
    (0, 0)
  }

#endif
