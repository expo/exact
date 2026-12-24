import ExactAppModules
import Foundation

#if os(macOS)
  import AppKit
#else
  import UIKit
#endif

@MainActor
func verifyLatestDelivery() async throws {
  for cancel in [false, true] {
    let context = ExactModuleContext()
    defer { context.close() }
    let latest = ExactLatestSamples<Int>(context)
    let started = AsyncStream<Int>.makeStream()
    let release = DispatchSemaphore(value: 0)
    var published: [Data] = []
    let request = Swift.Task {
      try await latest.deliver { data in
        published.append(data)
        return true
      } encode: { value in
        precondition(!Thread.isMainThread)
        started.continuation.yield(value)
        if value == 1 {
          precondition(release.wait(timeout: .now() + 30) == .success)
        }
        return Data(String(value).utf8)
      }
    }
    latest.offer(0)
    latest.offer(1)
    latest.flush()
    var encodes = started.stream.makeAsyncIterator()
    let first = await encodes.next()
    precondition(first == 1)

    #if os(macOS)
      let field = NSTextView()
      field.insertText("a", replacementRange: NSRange(location: 0, length: 0))
      precondition(field.string == "a")
    #else
      let field = UITextField()
      field.insertText("a")
      precondition(field.text == "a")
    #endif

    // Another session can finish while this one is blocked. Its final nil
    // is a sample, distinct from an empty stream.
    let other = ExactModuleContext()
    defer { other.close() }
    let input = AsyncStream<Int?> { values in
      values.yield(nil)
      values.finish()
    }
    let terminal = try await ExactLatestSamples(other).observe(input, { _ in true }) {
      try JSONEncoder().encode($0)
    }
    precondition(terminal == Data("null".utf8))

    for value in 2..<1000 {
      latest.offer(value)
      latest.flush()
    }
    latest.offer(1000)
    if cancel { request.cancel() }
    latest.finish(flushing: !cancel)
    latest.offer(1001)
    latest.flush()
    release.signal()
    let result = await request.result
    started.continuation.finish()
    var rest: [Int] = []
    while let value = await encodes.next() { rest.append(value) }
    if cancel {
      guard case .failure(is CancellationError) = result else { fatalError("expected retirement") }
      precondition(rest.isEmpty && published.isEmpty)
    } else {
      let last = try result.get()
      precondition(rest == [1000] && published == [last] && last == Data("1000".utf8))
    }
  }
}
