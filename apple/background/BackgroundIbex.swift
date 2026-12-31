import ExactBackgroundAdapter
import Foundation

/// Strictly decodes a canonical `exact_plan::Value` reply (`unit`, `bool`, or `string`)
/// returned by a bundled JS background handler. Fails closed to `.retry` for empty,
/// truncated, trailing-byte, unknown-tag, or non-matching replies.
func exactDecodeBackgroundReply(_ data: Data) -> ExactBackgroundHandlerOutcome {
  let bytes = [UInt8](data)
  guard !bytes.isEmpty else { return .retry }
  switch bytes[0] {
  case 3:
    return bytes.count == 1 ? .done : .retry
  case 1:
    guard bytes.count == 2 else { return .retry }
    return bytes[1] == 1 ? .done : .retry
  case 2:
    guard bytes.count >= 5 else { return .retry }
    let len =
      Int(bytes[1])
      | (Int(bytes[2]) << 8)
      | (Int(bytes[3]) << 16)
      | (Int(bytes[4]) << 24)
    guard len >= 0, bytes.count == 5 + len else { return .retry }
    guard let text = String(bytes: bytes[5..<(5 + len)], encoding: .utf8) else { return .retry }
    return text == "done" ? .done : .retry
  default:
    return .retry
  }
}

/// Runs a bundled JS background handler on a fresh Ibex carrier, logging errors and
/// decoding canonical `exact_plan::Value` replies fail-closed to `.retry`.
func exactRunBundledCarrier(
  _ handlerName: String,
  args: Data = Data([6, 0, 0, 0, 0]),
  plan: Data,
  ibc: Data,
  invoke: (
    UnsafeMutableRawPointer, UnsafePointer<UInt8>?, Int, UnsafePointer<UInt8>?, Int,
    UnsafeMutablePointer<UnsafePointer<UInt8>?>, UnsafeMutablePointer<Int>
  ) -> Bool,
  stillAuthorized: () -> Bool = { true },
  prepareHTTP: ((UnsafeMutableRawPointer) -> AnyObject?)? = nil
) -> ExactBackgroundHandlerOutcome {
  let handle = plan.withUnsafeBytes { p in
    ibc.withUnsafeBytes { b in
      exact_ibex_carrier_create(
        p.bindMemory(to: UInt8.self).baseAddress, p.count,
        b.bindMemory(to: UInt8.self).baseAddress, b.count
      )
    }
  }
  guard let handle else { return .retry }
  defer { exact_ibex_carrier_free(handle) }
  let transport = prepareHTTP?(handle)
  guard prepareHTTP == nil || transport != nil, stillAuthorized() else { return .retry }
  defer { withExtendedLifetime(transport) {} }
  var outPtr: UnsafePointer<UInt8>?
  var outLen = 0
  var nameCopy = handlerName
  let ok = nameCopy.withUTF8 { src in
    args.withUnsafeBytes { argBuf in
      invoke(
        handle,
        src.baseAddress,
        src.count,
        argBuf.bindMemory(to: UInt8.self).baseAddress,
        argBuf.count,
        &outPtr,
        &outLen
      )
    }
  }
  guard ok, stillAuthorized() else {
    var errLen = 0
    if let errPtr = exact_ibex_carrier_error(handle, &errLen), errLen > 0 {
      let msg = String(decoding: UnsafeBufferPointer(start: errPtr, count: errLen), as: UTF8.self)
      NSLog("Exact background handler %@ failed: %@", handlerName, msg)
    }
    return .retry
  }
  let reply = (outPtr != nil && outLen > 0) ? Data(bytes: outPtr!, count: outLen) : Data()
  return exactDecodeBackgroundReply(reply)
}
