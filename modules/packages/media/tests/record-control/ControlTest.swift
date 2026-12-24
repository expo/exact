import AVFoundation
import ActivityKit
import ExactAppModules
import ExactMedia
import ExactModules
import UIKit

extension AppDelegate {
  func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?
  ) -> Bool {
    Task { await testControl() }
    return true
  }

  private func testControl() async {
    let granted = AVAudioApplication.shared.recordPermission == .granted
    var failures: [String] = []
    defer {
      let state = granted ? "granted" : "denied"
      let file = "control-\(state)-\(getpid()).json"
      try! JSONEncoder().encode(failures).write(
        to: URL.documentsDirectory.appendingPathComponent(file), options: .atomic)
    }
    func active() -> Bool {
      Activity<RecordingAttributes>.activities.contains { $0.activityState == .active }
    }
    func expect(_ message: @autoclosure () -> String, _ test: () -> Bool) async throws {
      let deadline = ContinuousClock.now + .seconds(4)
      while !test() {
        if ContinuousClock.now >= deadline {
          failures.append(message())
          return
        }
        try await Task.sleep(for: .milliseconds(50))
      }
    }
    func refuse(_ error: ModuleCallError) async {
      do {
        _ = try await RecordAudio().perform()
        failures.append("Accepted instead of \(error)")
      } catch let actual {
        if actual as? ModuleCallError != error { failures.append("Unexpected refusal \(actual)") }
      }
    }
    do {
      try await expect("App inactive") { UIApplication.shared.applicationState == .active }
      guard granted else {
        await refuse(.grantDenied(capability: "media.microphone"))
        if active() { failures.append("Activity after denial") }
        return
      }
      UserDefaults.standard.set(true, forKey: "rejectStart")
      await refuse(.custom(code: "RecordStartFailed", message: "AVAudioRecorder failed to start"))
      UserDefaults.standard.removeObject(forKey: "rejectStart")
      try await expect("Activity after failed start") { !active() }

      let sdk = ExactSDKHost()
      let context = ExactModuleContext()
      let call = CallContext(
        sessionId: 1, generation: 1, owner: 1, requestId: 1,
        origin: .userGesture, userActivation: true, foreground: true)
      sdk.begin(call) { true }
      sdk.bind(context, call, grants: ["media.microphone", "fs.read", "fs.write"])
      let provider = ExactMediaProvider().init(context: context)
      let args = Data("{}".utf8)
      var meter: Task<Data, Error>?
      var peak = -1.0
      defer {
        meter?.cancel()
        provider.destroy()
        context.close()
        sdk.close()
      }
      for capped in [false, true] {
        _ = try await RecordAudio().perform()
        try await expect("Missing activity") { active() }
        let audio = AVAudioSession.sharedInstance()
        if audio.category != .playAndRecord || !audio.categoryOptions.contains(.mixWithOthers) {
          failures.append("Mixing disabled")
        }
        await refuse(.busy(resource: "microphone"))
        if meter == nil {
          meter = Task {
            try await ExactMediaInvoke(provider, "audioLevel", call, args) { data in
              peak = try! JSONDecoder().decode(Double.self, from: data)
              return true
            }
          }
        }
        try await expect("No level with capped=\(capped), peak \(peak)") { abs(peak - 0.5) < 0.001 }
        if capped {
          NotificationCenter.default.post(name: .init("ReachLimit"), object: nil)
          try await expect("Activity after cutoff") { !active() }
          await refuse(.busy(resource: "microphone"))
        }
        let data = try await ExactMediaInvoke(provider, "stopAudioRecording", call, args)
        let clip = try JSONDecoder().decode(RecordingOutput.self, from: data)
        guard let path = clip.path else {
          failures.append("Missing clip path")
          return
        }
        let bytes = try await context.readFile(path, for: call)
        if bytes.isEmpty || clip.durationMs != 1000 { failures.append("Invalid clip") }
        try await context.removeFile(path, for: call)
        try await expect("Activity after Stop") { !active() }
        try await expect("Level after Stop") { peak == 0 }
      }
    } catch { failures.append(String(describing: error)) }
  }
}
