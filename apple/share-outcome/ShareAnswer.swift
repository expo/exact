import Foundation

/// A share can finish during a scene acknowledgement. Post after the drain returns.
@MainActor final class ShareAnswer {
  private weak var host: SessionView?
  private let session: UnsafeMutableRawPointer?
  private let ticket: UInt64
  private var answered = false

  init(_ host: SessionView, _ ticket: UInt64) {
    self.host = host
    session = host.session
    self.ticket = ticket
  }

  func finish(_ result: String) {
    guard !answered else { return }
    answered = true
    DispatchQueue.main.async { self.post(result) }
  }

  private func post(_ result: String) {
    guard let host, let session, session == host.session else { return }
    guard host.postShareAnswer(ticket, result) else {
      DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(16)) { self.post(result) }
      return
    }
  }
}
