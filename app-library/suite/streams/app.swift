import ExactApp
import ExactTypes

final class StreamsApp {
  private var feed: Stream<Price>?

  func prices(_ out: Stream<Price>) async throws {
    try await out.send(Price(amount: 10.0, currency: "USD"))
    try await sleep(milliseconds: 5)
    try await out.send(Price(amount: 20.0, currency: "USD"))
    try await out.send(Price(amount: 30.0, currency: "USD"))
    // The feed stays open, as a live one does.
    feed = out
  }

  func ticks(_ out: EveryStream<Double>) async throws {
    for n in 1...5 {
      try await out.send(Double(n))
    }
    out.close()
  }

  func countTo(_ id: String, _ out: EveryStream<Double>) async throws {
    for n in 1...(id.count + 2) {
      try await out.send(Double(n))
    }
  }

  func silent(_ out: Stream<Double>) async throws {}

  func tableStream(_ out: Stream<Table<Row>>) async throws {
    var b1 = TableBuilder<Row>()
    try b1.push(Row(id: 1.0, label: "alpha"))
    try await out.send(b1.finish())
    try await sleep(milliseconds: 5)
    var b2 = TableBuilder<Row>()
    try b2.push(Row(id: 1.0, label: "alpha"))
    try b2.push(Row(id: 2.0, label: "beta"))
    try await out.send(b2.finish())
    out.close()
  }

  func bytesStream(_ out: Stream<Bytes>) async throws {
    try await out.send(Bytes("first"))
    try await sleep(milliseconds: 5)
    try await out.send(Bytes("stream-bytes-ok"))
    out.close()
  }
}

let exactApp = exactExport(
  StreamsApp.self,
  "prices",
  "ticks",
  "tableStream",
  "bytesStream",
  "countTo",
  "silent"
)
