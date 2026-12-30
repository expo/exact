import AVFAudio
import ExactAppModules
import UIKit

@MainActor public func simulateCall(_ module: ExactModule) {
  let receiver = (module as! ExactCallsModule).receiver!
  let id = UUID(uuidString: "04d6934d-e146-488f-b671-5bb609bfdf29")!
  let kit = receiver.provider
  receiver.registry.send(["id": id.uuidString, "displayName": "Front desk", "video": false]) {}
  kit.reports[0].2(nil)
  receiver.provider(kit, perform: CXAnswerCallAction(id))
  receiver.provider(kit, didActivate: AVAudioSession.sharedInstance())
  let other = UUID(uuidString: "04d6934d-e146-488f-b671-5bb609bfdf30")!
  receiver.registry.send(["id": other.uuidString, "displayName": "Office", "video": false]) {}
  kit.reports[1].2(nil)
  receiver.provider(kit, perform: CXEndCallAction(other))
  // Hold launch until the server has acknowledged both actions or the test has failed.
  let deadline = Date().addingTimeInterval(5)
  while !UserDefaults.standard.bool(forKey: "decline") && Date() < deadline {
    RunLoop.main.run(mode: .default, before: deadline)
  }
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
