import Foundation

// MetricKit has no public payload initializer. Supply the SDK properties from its JSON.
struct MXDiagnosticPayload: Decodable {
  let timeStampEnd: Date
  let crashDiagnostics: [Diagnostic]?
  let hangDiagnostics: [Diagnostic]?

  struct Diagnostic: Decodable {
    struct Info: Decodable {
      let appVersion: String
      let signal: Int?
      let exceptionType: Int?
    }
    let diagnosticMetaData: Info
    var applicationVersion: String { diagnosticMetaData.appVersion }
    var signal: NSNumber? { diagnosticMetaData.signal.map(NSNumber.init(value:)) }
    var exceptionType: NSNumber? { diagnosticMetaData.exceptionType.map(NSNumber.init(value:)) }
  }
}

protocol MXMetricManagerSubscriber {
  func didReceive(_ payloads: [MXDiagnosticPayload])
}

struct MXMetricManager {
  static let shared = Self()
  var pastDiagnosticPayloads: [MXDiagnosticPayload] { [] }
  func add(_: MXMetricManagerSubscriber) {}
  func remove(_: MXMetricManagerSubscriber) {}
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

    let pair = AsyncStream<[ExitReason]>.makeStream()
    let reader = ExitReader(pair.continuation)
    let report = try payload(15)
    reader.didReceive([report, report])
    reader.didReceive([report])
    reader.didReceive(try (10...19).map(payload))
    pair.continuation.finish()
    var it = pair.stream.makeAsyncIterator()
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
    let next = await it.next()!
    precondition(
      next.count == 16 && next.first?.at == 1_767_225_619_000 && next.last?.at == 1_767_225_612_000)
    precondition(next.filter { $0.at == 1_767_225_615_000 } == first)
    let end = await it.next()
    precondition(end == nil)
  }
}
