// Both ends of watch.sync share the same snapshot format (LLP 1172.016 E4).
import Foundation

struct WatchSnapshot {
  let revision: Int
  let states: [String: String]

  static func revision(_ context: [String: Any]) -> Int {
    if let revision = context["revision"] as? Int { return revision }
    // A phone built before numbered snapshots sent only the date.
    guard let date = context["sent"] as? Date else { return 0 }
    return Int(date.timeIntervalSince1970 * 1_000_000)
  }

  static func read(_ context: [String: Any], names: Set<String>, after last: Int) -> Self? {
    let next = revision(context)
    guard context["format"] as? Int == 1, next > last,
      let values = context["state"] as? [String: String]
    else { return nil }
    let states = values.filter { names.contains($0.key) && !$0.value.contains("\0") }
    return states.isEmpty ? nil : Self(revision: next, states: states)
  }

  static func make(_ states: [String: String], after last: Int, now: Date) throws -> [String: Any] {
    // Start a fresh installation at the current time. A clock correction cannot move an
    // installed sender behind its last context.
    let revision = max(last + 1, Int(now.timeIntervalSince1970 * 1_000_000))
    let context: [String: Any] = ["format": 1, "revision": revision, "state": states, "sent": now]
    let size = try PropertyListSerialization.data(
      fromPropertyList: context, format: .binary, options: 0
    ).count
    guard size <= 65_536 else { throw TooLarge(bytes: size) }
    return context
  }

  struct TooLarge: Error {
    let bytes: Int
  }
}

#if os(iOS) || os(watchOS)
  import WatchConnectivity

  @MainActor final class PhoneLink: NSObject, WCSessionDelegate {
    private let keys: [String: String]
    private let names: Set<String>
    private var sent: [String: Data] = [:]
    private let inbox = "exact.watch.received"
    private var latest: WatchSnapshot?
    var receive: (([String: String]) -> Void)? {
      didSet {
        if let latest { receive?(latest.states) }
      }
    }

    init(app: String, send: [String], receive: [String]) {
      let prefix = app == Bundle.main.bundleIdentifier ? "exact." : "exact.app.\(app)."
      keys = Dictionary(uniqueKeysWithValues: send.map { ($0, "\(prefix)state.\($0)") })
      names = Set(receive)
      super.init()
      latest = WatchSnapshot.read(
        UserDefaults.standard.dictionary(forKey: inbox) ?? [:], names: names, after: 0)
      guard WCSession.isSupported() else { return }
      WCSession.default.delegate = self
      WCSession.default.activate()
    }

    func send() {
      guard !keys.isEmpty, WCSession.isSupported() else { return }
      let session = WCSession.default
      guard session.activationState == .activated else { return }
      #if os(iOS)
        guard session.isWatchAppInstalled else { return }
      #endif
      var states: [String: String] = [:]
      for (name, key) in keys { states[name] = UserDefaults.standard.string(forKey: key) }
      let saved = states.mapValues { Data($0.utf8) }
      guard !saved.isEmpty, saved != sent else { return }
      do {
        let last = WatchSnapshot.revision(session.applicationContext)
        try session.updateApplicationContext(WatchSnapshot.make(states, after: last, now: Date()))
        sent = saved
      } catch let error as WatchSnapshot.TooLarge {
        NSLog("watch.sync holds %d bytes, over 65536. Shorten a state.", error.bytes)
      } catch {
        NSLog("watch.sync was not sent: %@", String(describing: error))
      }
    }

    private func read(_ context: [String: Any]) {
      guard let next = WatchSnapshot.read(context, names: names, after: latest?.revision ?? 0)
      else { return }
      // Keep the revision and its values together. Replay them on open if the app stopped
      // between receiving the context and committing the turn.
      UserDefaults.standard.set(
        ["format": 1, "revision": next.revision, "state": next.states], forKey: inbox)
      latest = next
      receive?(next.states)
    }

    nonisolated func session(
      _ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?
    ) {
      guard state == .activated else { return }
      DispatchQueue.main.async {
        self.read(WCSession.default.receivedApplicationContext)
        self.sent = [:]
        self.send()
      }
    }

    nonisolated func session(
      _ session: WCSession, didReceiveApplicationContext context: [String: Any]
    ) {
      DispatchQueue.main.async { self.read(context) }
    }

    #if os(iOS)
      nonisolated func sessionWatchStateDidChange(_ session: WCSession) {
        DispatchQueue.main.async {
          self.sent = [:]
          self.send()
        }
      }
      nonisolated func sessionDidBecomeInactive(_ session: WCSession) {}
      nonisolated func sessionDidDeactivate(_ session: WCSession) { session.activate() }
    #endif
  }
#endif
