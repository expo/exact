import ExactAppModules
import Foundation

import enum ExactModules.ModuleCallError

@MainActor
final class ExactLatestSamples<Element: Sendable> {
  // Queue only a wake so offers can replace the pending sample until the
  // consumer takes it, even if the previous encode spans several frames.
  private let ready = AsyncStream<Void>.makeStream(bufferingPolicy: .bufferingNewest(1))
  private let context: ExactModuleContext
  private var frame: ExactTicket?
  private var pending: Element?
  private var finished = false

  init(_ context: ExactModuleContext) {
    self.context = context
  }

  func offer(_ element: Element) {
    guard !finished else { return }
    if pending == nil {
      frame = context.frames { [weak self] _ in self?.flush() }
    }
    pending = .some(element)
  }

  func flush() {
    guard let frame else { return }
    frame.stop()
    self.frame = nil
    ready.continuation.yield(())
  }

  func finish(flushing: Bool) {
    finished = true
    if !flushing { pending = nil }
    flush()
    ready.continuation.finish()
  }

  // An actor hop keeps the request's cancellation state throughout the encode.
  private actor Encoder {
    func encode(_ value: Element, using body: @Sendable (Element) throws -> Data)
      -> Swift.Result<Data, Swift.Error>
    {
      Swift.Result {
        try Swift.Task.checkCancellation()
        return try body(value)
      }
    }
  }

  func deliver(_ publish: @MainActor (Data) -> Bool, encode: @Sendable (Element) throws -> Data)
    async throws -> Data
  {
    let encoder = Encoder()
    var last: Data?
    for await _ in ready.stream {
      guard let value = pending else { break }
      pending = nil
      let result = await encoder.encode(value, using: encode)
      try Swift.Task.checkCancellation()
      // Only a newer frame or the final flush can supersede this frame.
      if pending != nil && frame == nil { continue }
      let sample = try result.get()
      guard publish(sample) else { throw CancellationError() }
      last = sample
    }
    try Swift.Task.checkCancellation()
    guard let last else { throw ModuleCallError.declaredRefusal(reason: "empty stream") }
    return last
  }

  func observe(
    _ input: AsyncStream<Element>, _ publish: @MainActor (Data) -> Bool,
    encode: @Sendable (Element) throws -> Data
  ) async throws -> Data {
    async let producer: Void = receive(input)
    let last = try await deliver(publish, encode: encode)
    await producer
    return last
  }

  private func receive(_ input: AsyncStream<Element>) async {
    for await element in input {
      if Swift.Task.isCancelled { break }
      offer(element)
    }
    finish(flushing: !Swift.Task.isCancelled)
  }
}
