import ExactAppModules
import ExactModules
import UIKit
import WatchConnectivity

final class WatchPulseModule: ExactModule {
  private var link: PhoneLink?

  func watchPulse(context: CallContext) -> AsyncStream<PulseReading> {
    link?.close()
    let next = PhoneLink()
    link = next
    return next.open()
  }

  override func destroy() { link?.close() }
}

@MainActor
private final class PhoneLink: NSObject, WCSessionDelegate {
  private let subscription = PulseSubscription()

  func open() -> AsyncStream<PulseReading> {
    let stream = subscription.display.open { [weak self] in self?.close() }
    guard WCSession.isSupported(), WCSession.default.delegate == nil else {
      subscription.end()
      return stream
    }
    let session = WCSession.default
    session.delegate = self
    if session.activationState == .activated { connect() } else { session.activate() }
    return stream
  }

  func close() {
    subscription.end()
    if WCSession.isSupported(), WCSession.default.delegate === self {
      WCSession.default.delegate = nil
    }
  }

  private func connect() {
    let session = WCSession.default
    guard session.delegate === self, session.activationState == .activated else { return close() }
    guard session.isPaired, session.isWatchAppInstalled else { return close() }
    guard session.isReachable else {
      if subscription.started { close() }
      return
    }
    subscription.follow { request, reply in
      guard UIApplication.shared.applicationState == .active, session.isReachable else {
        return reply(Data())
      }
      session.sendMessageData(request) { data in
        DispatchQueue.main.async { reply(data) }
      } errorHandler: { _ in
        DispatchQueue.main.async { reply(Data()) }
      }
    }
  }

  nonisolated func session(
    _ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?
  ) {
    DispatchQueue.main.async { self.connect() }
  }

  nonisolated func sessionWatchStateDidChange(_ session: WCSession) {
    DispatchQueue.main.async { self.connect() }
  }

  nonisolated func sessionReachabilityDidChange(_ session: WCSession) {
    DispatchQueue.main.async { self.connect() }
  }

  nonisolated func sessionDidBecomeInactive(_ session: WCSession) {
    DispatchQueue.main.async { self.close() }
  }

  nonisolated func sessionDidDeactivate(_ session: WCSession) {
    DispatchQueue.main.async { self.close() }
  }
}
