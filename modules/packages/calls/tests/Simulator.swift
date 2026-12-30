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
  // Hold launch until the server has acknowledged Answer or the test has failed.
  let deadline = Date().addingTimeInterval(5)
  while !UserDefaults.standard.bool(forKey: "answer") && Date() < deadline {
    RunLoop.main.run(mode: .default, before: deadline)
  }
  Task { @MainActor in
    for await _ in NotificationCenter.default.notifications(named: UIScene.didActivateNotification)
    {
      receiver.provider(kit, perform: CXEndCallAction(id))
      return
    }
  }
}
