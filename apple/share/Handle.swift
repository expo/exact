import UIKit

extension Controller {
  func receive(_ text: String?, group: String) {
    guard let text, ShareInbox.accepts(text) else { return save(nil, group: group) }
    var settled = false
    let deadline = ContinuousClock.now + .seconds(10)
    func finish(_ reply: (done: Bool, line: String)?) {
      guard !settled else { return }
      settled = true
      guard let reply, ContinuousClock.now < deadline else {
        return save(text, group: group)
      }
      spinner.stopAnimating()
      let alert = UIAlertController(
        title: reply.done ? "✓" : "Can't accept share", message: reply.line, preferredStyle: .alert)
      alert.addAction(
        UIAlertAction(title: "OK", style: .default) { [weak self] _ in
          if reply.done {
            self?.extensionContext?.completeRequest(returningItems: nil)
          } else {
            self?.extensionContext?.cancelRequest(withError: CocoaError(.userCancelled))
          }
        })
      present(alert, animated: false)
    }
    let timeout = Task {
      do {
        try await Task.sleep(until: deadline, tolerance: .zero, clock: .continuous)
        finish(nil)
      } catch is CancellationError {}
    }
    Task {
      let reply = await Task.detached { Self.invoke(text, deadline) }.value
      timeout.cancel()
      finish(reply)
    }
  }

  private nonisolated static func invoke(
    _ text: String, _ deadline: ContinuousClock.Instant
  ) -> (Bool, String)? {
    guard let name = Bundle.main.object(forInfoDictionaryKey: "ExactShareHandler") as? String,
      let field = Bundle.main.object(forInfoDictionaryKey: "ExactShareField") as? String,
      let url = Bundle.main.url(forResource: "share", withExtension: "ibc"),
      let code = try? Data(contentsOf: url, options: .mappedIfSafe), !code.isEmpty
    else { return nil }
    var done = false
    let capacity = 1024
    var message = [UInt8](repeating: 0, count: capacity)
    var input = text
    // Leave time for the VM to unwind before the sheet's independent deadline.
    let budget = ContinuousClock.now.duration(to: deadline) - .milliseconds(100)
    guard budget >= .milliseconds(1) else { return nil }
    let length = code.withUnsafeBytes { bytes in
      input.withUTF8 { utf8 in
        exact_share_handle(
          bytes.bindMemory(to: UInt8.self).baseAddress, code.count, name, field, utf8.baseAddress,
          utf8.count, UInt64(budget / .milliseconds(1)), &message, capacity, &done)
      }
    }
    guard length > 0 else { return nil }
    return (done, String(decoding: message.prefix(length), as: UTF8.self))
  }
}
