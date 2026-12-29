import ExactAppModules
import Foundation

import struct ExactModules.CallContext

final class WordsModule: ExactModule {
  private var rows: [Int: String] = [:]
  private var output: AsyncStream<String>.Continuation?
  private var pending: [CheckedContinuation<Void, Never>] = []
  private var listener: NSObjectProtocol?
  private var retired = false
  private var waiting: CheckedContinuation<Void, Never>?
  private var finished = 0
  private weak var next: WordsModule?

  func words(context: CallContext, args: LocalWords_WordsStreamInput) -> AsyncStream<String> {
    precondition(output == nil)
    rows[7] = args.account
    return AsyncStream { continuation in
      output = continuation
      continuation.yield("Row 7: " + rows[7]!)
    }
  }

  private func hold() async {
    await withCheckedContinuation { continuation in
      pending.append(continuation)
      if pending.count == 2 {
        listener = NotificationCenter.default.addObserver(
          forName: Notification.Name("ReleaseWords"), object: nil, queue: nil
        ) { [self] notice in
          let receiver = notice.object as! WordsModule
          MainActor.assumeIsolated {
            precondition(self.retired)
            self.next = receiver
            NotificationCenter.default.removeObserver(self.listener!)
            for work in self.pending { work.resume() }
            self.pending.removeAll()
          }
        }
        output?.yield("Holding two calls")
      }
    }
  }

  private func finishedCall() {
    finished += 1
    if finished == 2 { next?.waiting?.resume() }
  }

  func readWord(context: CallContext, args: LocalWords_ReadWordArgs) async throws -> String {
    await hold()
    defer { finishedCall() }
    return rows[7]!
  }

  func editWord(context: CallContext, args: LocalWords_EditWordArgs) async throws {
    await hold()
    defer { finishedCall() }
    try Task.checkCancellation()
    preconditionFailure("A retired edit started")
  }

  func releaseWork(context: CallContext, args: LocalWords_ReleaseWorkArgs) async throws {
    await withCheckedContinuation { continuation in
      waiting = continuation
      NotificationCenter.default.post(name: Notification.Name("ReleaseWords"), object: self)
    }
    waiting = nil
    output?.yield("Released: " + rows[7]!)
  }

  override func destroy() {
    retired = true
    output?.finish()
  }
}
