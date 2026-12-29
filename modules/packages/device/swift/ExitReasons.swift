import ExactModules
import Foundation
import MetricKit
import os

extension ExactDeviceModule {
  func exitReasons(context _: CallContext) -> AsyncStream<[ExitReason]> {
    let pair = AsyncStream<[ExitReason]>.makeStream(bufferingPolicy: .bufferingNewest(1))
    let reader = ExitReader(pair.continuation)
    pair.continuation.onTermination = { _ in MXMetricManager.shared.remove(reader) }
    MXMetricManager.shared.add(reader)
    reader.didReceive(MXMetricManager.shared.pastDiagnosticPayloads)
    return pair.stream
  }
}

final class ExitReader: NSObject, MXMetricManagerSubscriber, Sendable {
  let output: AsyncStream<[ExitReason]>.Continuation
  private let history = OSAllocatedUnfairLock<[ExitReason]?>(initialState: nil)

  init(_ output: AsyncStream<[ExitReason]>.Continuation) {
    self.output = output
  }

  func didReceive(_ payloads: [MXDiagnosticPayload]) {
    let reports = payloads.map(records)
    history.withLock { history in
      var next = history ?? []
      for incoming in reports {
        // Several diagnostics can share a report time and even the same signal.
        // Match each occurrence once when past and live deliveries overlap.
        for entry in incoming {
          if let index = next.firstIndex(of: entry) { next.remove(at: index) }
        }
        next = Array((next + incoming).sorted { $0.at > $1.at }.prefix(16))
      }
      if next != history {
        history = next
        output.yield(next)
      }
    }
  }
}

private func records(_ payload: MXDiagnosticPayload) -> [ExitReason] {
  // MetricKit dates the reporting interval. A diagnostic has no individual timestamp.
  let at = Int64((payload.timeStampEnd.timeIntervalSince1970 * 1000).rounded())
  var result: [ExitReason] = []
  for crash in payload.crashDiagnostics ?? [] {
    let code =
      crash.signal.map { signalName($0.int32Value) }
      ?? crash.exceptionType.map { "EXC_\($0)" } ?? "MXCrashDiagnostic"
    result.append(
      ExitReason(
        at: at, reason: "native-crash", foreground: nil,
        version: crash.applicationVersion, detail: code))
  }
  for hang in payload.hangDiagnostics ?? [] {
    result.append(
      ExitReason(
        at: at, reason: "not-responding", foreground: nil,
        version: hang.applicationVersion, detail: "MXHangDiagnostic"))
  }
  return result
}

private func signalName(_ signal: Int32) -> String {
  switch signal {
  case SIGABRT: "SIGABRT"
  case SIGBUS: "SIGBUS"
  case SIGFPE: "SIGFPE"
  case SIGILL: "SIGILL"
  case SIGKILL: "SIGKILL"
  case SIGSEGV: "SIGSEGV"
  case SIGTRAP: "SIGTRAP"
  default: "SIG\(signal)"
  }
}
