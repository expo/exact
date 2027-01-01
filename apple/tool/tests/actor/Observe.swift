import UIKit

extension ScreenController {
  func armLaunchMark() {
    guard observer == nil else { return }
    observer = FrameObserver(controller: self)
    observer?.start()
  }
}

extension FrameObserver {
  @MainActor func reportLaunchMark() {
    guard let session = controller?.sessions.first, let ms = proxy["launchProxyMs"] as? Double
    else { exit(1) }
    let probe = ActorReading(session)
    probe.start(ms)
  }
}

// The display link retains the reading until the last reset has reached the screen.
@MainActor private final class ActorReading: NSObject {
  private let session: SessionView
  private var visit = 0
  private var resets = 0
  private var peak: UInt64 = 0
  private let deadline = CACurrentMediaTime() + 60

  init(_ session: SessionView) { self.session = session }

  private func report(_ line: String) {
    do {
      try FileHandle.standardOutput.write(contentsOf: Data((line + "\n").utf8))
    } catch {
      exit(1)
    }
  }

  func start(_ ms: Double) {
    guard let url = Bundle.main.executableURL,
      let size = try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize
    else { exit(1) }
    report("exact-launch-mark \(size) \(ms)")
    CADisplayLink(target: self, selector: #selector(step)).add(to: .main, forMode: .common)
  }

  private func footprint() -> UInt64 {
    var info = task_vm_info_data_t()
    var count = mach_msg_type_number_t(
      MemoryLayout.size(ofValue: info) / MemoryLayout<integer_t>.size)
    let result = withUnsafeMutablePointer(to: &info) {
      $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
        task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count)
      }
    }
    guard result == KERN_SUCCESS else { exit(1) }
    return info.phys_footprint
  }

  @objc private func step() {
    guard CACurrentMediaTime() < deadline, session.failure == nil else { exit(1) }
    let bytes = footprint()
    peak = max(bytes, peak)
    let views = session.views.values
    guard views.contains(where: { ($0 as? UILabel)?.text == "task 127 revision \(visit)" })
    else { return }
    if visit == 0 {
      report("actor-footprint \(resets) \(bytes) \(peak)")
      if resets == 4 { exit(0) }
    }
    let reset = visit == 15
    let title = reset ? "Sign out" : "Next"
    guard
      let button = views.compactMap({ $0 as? UIButton }).first(where: {
        $0.accessibilityLabel == title || $0.currentTitle == title
      })
    else { exit(1) }
    if reset { resets += 1 }
    visit = reset ? 0 : visit + 1
    button.sendActions(for: .touchUpInside)
  }
}

// A navigation plan shares FrameObserver with the simulator's walk. This
// reading drives the two buttons itself on both destinations.
typealias WalkKeyboard = Never
extension FrameObserver {
  func navigationWalk(_ controller: ScreenController) -> Bool { false }
}
