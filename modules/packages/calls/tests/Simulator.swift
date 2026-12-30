import AVFAudio
import ExactAppModules
import UIKit

@MainActor public func simulateCall(_ module: ExactModule) {
  // Keep launch open until the loopback server acknowledges each action.
  let deadline = Date().addingTimeInterval(10)
  func waitFor(_ kind: String) {
    while !UserDefaults.standard.bool(forKey: kind) && Date() < deadline {
      RunLoop.main.run(mode: .default, before: deadline)
    }
  }
  let receiver = (module as! ExactCallsModule).receiver!
  let id = UUID(uuidString: "04d6934d-e146-488f-b671-5bb609bfdf29")!
  let kit = receiver.provider
  receiver.registry.send(["id": id.uuidString, "displayName": "Front desk", "video": false]) {}
  kit.reports[0].2(nil)
  waitFor("incoming")
  receiver.provider(kit, perform: CXAnswerCallAction(id))
  waitFor("answer")
  receiver.provider(kit, didActivate: AVAudioSession.sharedInstance())
  let other = UUID(uuidString: "04d6934d-e146-488f-b671-5bb609bfdf30")!
  receiver.registry.send(["id": other.uuidString, "displayName": "Office", "video": false]) {}
  kit.reports[1].2(nil)
  receiver.provider(kit, perform: CXEndCallAction(other))
  waitFor("decline")
  receiver.provider(kit, didDeactivate: AVAudioSession.sharedInstance())
  Task { @MainActor in
    while true {
      let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
      if let window = scenes.first?.keyWindow, let root = window.rootViewController {
        root.view.layoutIfNeeded()
        receiver.provider(kit, perform: CXEndCallAction(id))
        return
      }
      try await Task.sleep(for: .milliseconds(50))
    }
  }
}
