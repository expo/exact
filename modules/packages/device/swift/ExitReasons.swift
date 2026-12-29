import CryptoKit
import ExactModules
import Foundation
import MetricKit
import os

extension ExactDeviceModule {
  func exitReasons(context _: CallContext) -> AsyncStream<[ExitReason]> {
    let pair = AsyncStream<[ExitReason]>.makeStream(bufferingPolicy: .bufferingNewest(1))
    let reader = ExitReader(pair.continuation)
    let key = UUID()
    readers[key] = { [continuation = pair.continuation] in continuation.finish() }
    pair.continuation.onTermination = { [weak self] _ in
      MXMetricManager.shared.remove(reader)
      Task { @MainActor in self?.readers[key] = nil }
    }
    MXMetricManager.shared.add(reader)
    reader.didReceive(MXMetricManager.shared.pastDiagnosticPayloads)
    return pair.stream
  }
}

final class ExitReader: NSObject, MXMetricManagerSubscriber, Sendable {
  let output: AsyncStream<[ExitReason]>.Continuation
  private struct Entry: Equatable {
    let report: SHA256.Digest
    let value: ExitReason
  }

  private let history = OSAllocatedUnfairLock<[Entry]?>(initialState: nil)

  init(_ output: AsyncStream<[ExitReason]>.Continuation) {
    self.output = output
  }

  func didReceive(_ payloads: [MXDiagnosticPayload]) {
    // Keep only the identity of the whole report alongside its public fields.
    // Two reports can contain indistinguishable crashes, even at the same time.
    let reports = payloads.map { payload in
      let data =
        (try? JSONSerialization.data(
          withJSONObject: payload.dictionaryRepresentation(), options: .sortedKeys))
        ?? payload.jsonRepresentation()
      return (SHA256.hash(data: data), records(payload))
    }
    history.withLock { history in
      var next = history ?? []
      var seen = Set(next.map(\.report))
      for (id, values) in reports where seen.insert(id).inserted {
        next += values.map { Entry(report: id, value: $0) }
      }
      next = Array(next.sorted { $0.value.at > $1.value.at }.prefix(16))
      if next != history {
        history = next
        output.yield(next.map(\.value))
      }
    }
  }
}

private func records(_ payload: MXDiagnosticPayload) -> [ExitReason] {
  // MetricKit dates the reporting interval. A diagnostic has no individual timestamp.
  let at = max(0, Int64((payload.timeStampEnd.timeIntervalSince1970 * 1000).rounded()))
  var result: [ExitReason] = []
  for crash in payload.crashDiagnostics ?? [] {
    var code =
      crash.signal.map { signalName($0.int32Value) }
      ?? crash.exceptionType.map { "EXC_\($0)" } ?? "MXCrashDiagnostic"
    while code.utf8.count > 64 { code.removeLast() }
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
