import Dispatch
import Foundation
import ObjectiveC

extension Data {
  fileprivate func withCarrierBytes<T>(_ body: (UnsafePointer<UInt8>?, Int) -> T) -> T {
    withUnsafeBytes { body($0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
  }
}

/// Session-owned off-main-thread host for the opt-in `ibex3` app carrier (`LLP 1208` S1, E8, P12).
public final class IbexCarrierHost: @unchecked Sendable {
  private let queue = DispatchQueue(label: "Exact IbexCarrier")
  private var raw: UnsafeMutableRawPointer?
  // The session's app calls run on this worker thread, so a slow call never holds main.
  private var worker: UnsafeMutableRawPointer?
  private var source: (plan: Data, ibc: Data)?
  // What the owner runs on main when the worker has more replies.
  private var ready: (() -> Void)?

  /// The worker retains this box until its last post, which runs on main.
  private final class Wake: @unchecked Sendable {
    weak var host: IbexCarrierHost?
    func schedule() {
      DispatchQueue.main.async { [self] in
        guard let host, host.wake === self else { return }
        host.ready?()
      }
    }
  }
  private var wake: Wake?

  private static let key = unsafeBitCast(IbexCarrierHost.self, to: UnsafeRawPointer.self)

  public static func attached(to owner: AnyObject) -> IbexCarrierHost? {
    objc_getAssociatedObject(owner, key) as? IbexCarrierHost
  }

  public static func attach(_ carrier: IbexCarrierHost?, to owner: AnyObject) {
    if let existing = attached(to: owner), existing !== carrier { existing.close() }
    objc_setAssociatedObject(owner, key, carrier, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }

  public static func detach(from owner: AnyObject) {
    attach(nil, to: owner)
  }

  /// Hand the session's new calls to the worker and deliver the replies it finished, on main.
  /// Returns false without waiting when the worker stopped; `ready` runs on main each time
  /// the worker has more replies.
  public func pumpSession(_ session: UnsafeMutableRawPointer, ready: @escaping () -> Void) -> Bool {
    self.ready = ready
    if worker == nil, let source { startWorker(source.plan, source.ibc) }
    guard let worker else { return false }
    return exact_mac_calls_pump(worker, session)
  }

  private func startWorker(_ plan: Data, _ ibc: Data) {
    let wake = Wake()
    wake.host = self
    self.wake = wake
    worker = plan.withCarrierBytes { planBytes, planCount in
      ibc.withCarrierBytes {
        exact_mac_calls_start(
          planBytes, planCount, $0, $1, nil, Unmanaged.passRetained(wake).toOpaque(),
          { context, _ in
            if let context { Unmanaged<Wake>.fromOpaque(context).takeUnretainedValue().schedule() }
          },
          { context in
            if let context { Unmanaged<Wake>.fromOpaque(context).release() }
          })
      }
    }
  }

  private func stopWorker() {
    if let worker { exact_mac_calls_close(worker) }
    worker = nil
    wake = nil
  }

  public init(plan: Data, ibc: Data) {
    install(plan, ibc)
  }

  private func install(_ plan: Data, _ ibc: Data) {
    source = (plan, ibc)
    raw = plan.withCarrierBytes { planBytes, planCount in
      ibc.withCarrierBytes { exact_ibex_carrier_create(planBytes, planCount, $0, $1) }
    }
  }

  public static func loadBundled(plan: Data) -> IbexCarrierHost? {
    guard let url = Bundle.main.url(forResource: "app", withExtension: "ibc"),
      let ibc = try? Data(contentsOf: url)
    else { return nil }
    return IbexCarrierHost(plan: plan, ibc: ibc)
  }

  public func reload(plan: Data, ibc: Data) {
    queue.sync {
      releaseHandle()
      install(plan, ibc)
    }
    stopWorker()
  }

  public func callSync(_ source: String, args: Data) throws -> Data {
    try queue.sync { try invoke(source, args: args) }
  }

  public func call(
    _ source: String,
    args: Data,
    completion: @escaping @Sendable (Result<Data, Error>) -> Void
  ) {
    queue.async { [self] in
      let outcome = Result { try invoke(source, args: args) }
      DispatchQueue.main.async { completion(outcome) }
    }
  }

  private func releaseHandle() {
    guard let handle = raw else { return }
    raw = nil
    exact_ibex_carrier_free(handle)
  }

  public func close() {
    queue.sync(execute: releaseHandle)
    source = nil
    stopWorker()
  }

  deinit { close() }

  private func invoke(_ source: String, args: Data) throws -> Data {
    func failure(_ code: Int, _ message: String) -> NSError {
      NSError(
        domain: "ExactIbexCarrier", code: code, userInfo: [NSLocalizedDescriptionKey: message])
    }
    guard let handle = raw else { throw failure(1, "ibex carrier is closed") }
    var outPtr: UnsafePointer<UInt8>?
    var outLen = 0
    var srcCopy = source
    let ok = srcCopy.withUTF8 { src -> Bool in
      args.withCarrierBytes { bytes, count in
        exact_ibex_carrier_call(handle, src.baseAddress, src.count, bytes, count, &outPtr, &outLen)
      }
    }
    if ok {
      if let outPtr, outLen > 0 { return Data(bytes: outPtr, count: outLen) }
      return Data()
    }
    var errLen = 0
    let errPtr = exact_ibex_carrier_error(handle, &errLen)
    let msg =
      errPtr.map { String(decoding: UnsafeBufferPointer(start: $0, count: errLen), as: UTF8.self) }
      ?? "ibex carrier call failed"
    throw failure(2, msg)
  }
}
