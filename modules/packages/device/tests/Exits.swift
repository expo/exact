import ExactAppModules
import ExactModules
import Foundation
import os

// MetricKit has no public payload initializer. Supply the SDK properties from its JSON.
struct MXDiagnosticPayload: Codable {
  func jsonRepresentation() -> Data { try! JSONEncoder().encode(self) }
  func dictionaryRepresentation() -> Any {
    try! JSONSerialization.jsonObject(with: jsonRepresentation())
  }

  let timeStampEnd: Date
  let crashDiagnostics: [Diagnostic]?
  let hangDiagnostics: [Diagnostic]?

  struct Diagnostic: Codable {
    struct Info: Codable {
      let appVersion: String
      let signal: Int?
      let exceptionType: Int?
    }
    let diagnosticMetaData: Info
    var applicationVersion: String { diagnosticMetaData.appVersion }
    var signal: NSNumber? { diagnosticMetaData.signal.map(NSNumber.init(value:)) }
    var exceptionType: String? { diagnosticMetaData.exceptionType.map(String.init) ?? extra }
    var extra: String?
  }
}

protocol MXMetricManagerSubscriber: AnyObject, Sendable {
  func didReceive(_ payloads: [MXDiagnosticPayload])
}

struct MXMetricManager {
  static let shared = Self()
  let subscriber = OSAllocatedUnfairLock<MXMetricManagerSubscriber?>(initialState: nil)
  let past = OSAllocatedUnfairLock<[MXDiagnosticPayload]>(initialState: [])
  var pastDiagnosticPayloads: [MXDiagnosticPayload] { past.withLock { $0 } }

  func add(_ reader: MXMetricManagerSubscriber) {
    subscriber.withLock {
      precondition($0 == nil)
      $0 = reader
    }
  }

  func remove(_ reader: MXMetricManagerSubscriber) {
    subscriber.withLock {
      precondition($0 === reader)
      $0 = nil
    }
  }
}

@main
enum Exits {
  @MainActor static func main() async throws {
    let decoder = JSONDecoder()
    decoder.dateDecodingStrategy = .iso8601
    func payload(_ second: Int) throws -> MXDiagnosticPayload {
      let json = """
        {"timeStampEnd":"2026-01-01T00:00:\(second)Z",
         "crashDiagnostics":[{"diagnosticMetaData":{
           "appVersion":"2.1","signal":6,"exceptionType":10,"terminationReason":"/private/path"}}],
         "hangDiagnostics":[{"diagnosticMetaData":{"appVersion":"2.0","hangDuration":"1 sec"}}]}
        """
      return try decoder.decode(MXDiagnosticPayload.self, from: Data(json.utf8))
    }

    let manager = MXMetricManager.shared
    let context = ExactModuleContext()
    let call = CallContext(
      sessionId: 1, generation: 1, owner: 1, requestId: 1, origin: .app,
      userActivation: false, foreground: true)
    let empty = ExactDeviceModule(context: context)
    var initial = empty.exitReasons(context: call).makeAsyncIterator()
    let noReports = await initial.next()
    precondition(noReports == [])
    empty.destroy()
    precondition(manager.subscriber.withLock { $0 == nil })
    let end = await initial.next()
    precondition(end == nil)

    let module = ExactDeviceModule(context: context)
    let report = try payload(15)
    manager.past.withLock { $0 = [report, report] }
    var it = module.exitReasons(context: call).makeAsyncIterator()
    let reader = manager.subscriber.withLock { $0 }!
    let first = await it.next()
    precondition(
      first == [
        ExitReason(
          at: 1_767_225_615_000, reason: "native-crash", foreground: nil, version: "2.1",
          detail: "SIGABRT"),
        ExitReason(
          at: 1_767_225_615_000, reason: "not-responding", foreground: nil, version: "2.0",
          detail: "MXHangDiagnostic"),
      ])
    let other = MXDiagnosticPayload(
      timeStampEnd: report.timeStampEnd, crashDiagnostics: report.crashDiagnostics,
      hangDiagnostics: nil)
    reader.didReceive([report, other, other, try payload(10)])
    let distinct = await it.next()!
    precondition(distinct.count == 5 && Array(distinct.prefix(3)) == first! + [first![0]])
    reader.didReceive(try (10...19).map(payload))
    let next = await it.next()!
    precondition(
      next.count == 16 && next.first?.at == 1_767_225_619_000 && next.last?.at == 1_767_225_612_000)
    precondition(next.filter { $0.at == 1_767_225_615_000 } == Array(distinct.prefix(3)))
    module.destroy()
    precondition(manager.subscriber.withLock { $0 == nil })

    typealias Crash = MXDiagnosticPayload.Diagnostic
    let crashes = [(nil, 10), (nil, nil), (11, nil), (99, nil)].map {
      Crash(diagnosticMetaData: .init(appVersion: "3", signal: $0.0, exceptionType: $0.1))
    }
    let long = Crash(
      diagnosticMetaData: .init(appVersion: "3", signal: nil, exceptionType: nil),
      extra: String(repeating: "界", count: 21))
    let early = MXDiagnosticPayload(
      timeStampEnd: Date(timeIntervalSince1970: -1), crashDiagnostics: crashes + [long],
      hangDiagnostics: nil)
    manager.past.withLock { $0 = [early] }
    let last = ExactDeviceModule(context: context)
    let stream = last.exitReasons(context: call)
    let task = Task {
      for await values in stream {
        precondition(values.allSatisfy { $0.at == 0 })
        precondition(
          values.map(\.detail) == [
            "EXC_10", "MXCrashDiagnostic", "SIGSEGV", "SIG99",
            "EXC_" + String(repeating: "界", count: 20),
          ])
        withUnsafeCurrentTask { $0?.cancel() }
      }
    }
    await task.value
    precondition(manager.subscriber.withLock { $0 == nil })
    last.destroy()
    context.close()
  }
}
