// Compile WorldView's device and lifecycle methods with a window and a world
// that we can drive on the main thread without an iOS simulator.
import Foundation
import QuartzCore

@MainActor
class UIView: NSObject {
  @objc dynamic var isHidden = false
  weak var superview: UIView?
  var window: UIWindow?
  let layer = CALayer()
  func didMoveToWindow() {}
  func didMoveToSuperview() {}
  func setNeedsLayout() {}
  func move(to parent: UIView?) {
    superview = parent
    layer.removeFromSuperlayer()
    parent?.layer.addSublayer(layer)
    didMoveToSuperview()
  }
}

final class UIWindow: UIView {
  static let didBecomeKeyNotification = Notification.Name("became key")
  static let didResignKeyNotification = Notification.Name("resigned key")
  var isKeyWindow = true {
    didSet {
      NotificationCenter.default.post(
        name: isKeyWindow ? Self.didBecomeKeyNotification : Self.didResignKeyNotification,
        object: self)
    }
  }
  enum State { case foregroundActive }
  let activationState = State.foregroundActive
  var windowScene: UIWindow? { self }
}

@MainActor
final class Pad {
  var active = false
  func setActive(_ active: Bool, running: Bool) { self.active = active }
}

@MainActor func exact_world_shake(_ handle: WorldView, _ generation: UInt32, _ time: Double) -> Bool
{
  handle.shakes.append(generation)
  return true
}

// WorldView observers

@MainActor
final class WorldView: UIView {
  let isShader = false
  var handle: WorldView? { self }
  var sensors: [CMMotionManager] = []
  var binding: UInt32 = 0
  var queries = 0
  var shakes: [UInt32] = []
  var input: Pad?
  var gamepads: WorldView { self }
  var audio: WorldView { self }
  var feedback: WorldView? { nil }
  var stopTrackingSize: (() -> Void)?
  private var lifecycleObservers: LifecycleObservers?
  var memoryPressure = 0

  func attachIfReady(_ view: WorldView) -> Bool { input != nil }
  func attachIfReady(worldHandle: WorldView, active: Bool) {}
  func exact_world_status(_ handle: WorldView, _ generation: inout UInt32) -> Bool {
    queries += 1
    generation = binding
    return false
  }
  func exact_world_set_visible(_ handle: WorldView, _ visible: Bool) {}
  func exact_world_set_focus(_ handle: WorldView, _ focus: Bool) {}
  func exact_world_set_suspended(_ handle: WorldView, _ suspended: Bool) {}
  func drainSurfaceRecord() {}
  func drainAnchors() {}
  func drainHaptics() {}
  func drainRefusals(endedBefore: Bool) {}
  func forgetTouches() {}
  func stop() {}
  func setActive(_ active: Bool) {}
  func pushPressure(force: Bool) {}
  func moved(to window: UIWindow?) {}
  func mountIfNeeded() {}
  func installLifecycleObservers(for window: UIWindow) {}

  private func wakeFromWorld() {
    typealias Callback = @convention(c) (UInt) -> Void
    func post(_ context: UInt, _ signal: @escaping Callback, _ release: @escaping Callback) {
      DispatchQueue.global().async {
        signal(context)
        release(context)
      }
    }
    let source = WorldWake(self)
    let wake = Unmanaged.passRetained(source).toOpaque()
    let before = queries
    post(worldViewWakeCallbacks)
    withExtendedLifetime(source) {
      let deadline = Date(timeIntervalSinceNow: 10)
      while queries == before {
        precondition(Date() < deadline, "ready wake")
        _ = RunLoop.main.run(mode: .default, before: deadline)
      }
    }
  }

  // WorldView methods

  static func check(_ samples: [CMMotionManager.Data]) {
    let world = WorldView()
    let token = NotificationCenter.default.addObserver(
      forName: CMMotionManager.created, object: nil, queue: .main
    ) { note in
      MainActor.assumeIsolated { world.sensors.append(note.object as! CMMotionManager) }
    }
    defer { NotificationCenter.default.removeObserver(token) }
    let window = UIWindow()
    let parent = UIView()
    parent.move(to: window)
    world.move(to: parent)
    world.window = window
    world.didMoveToWindow()
    world.drainWorldOutputs()
    precondition(world.queries == 1 && world.sensors.isEmpty, "unbound wake")
    precondition(world.accelerometerAvailable)
    world.sensors[0].isAccelerometerAvailable = false
    precondition(!world.accelerometerAvailable && world.sensors[0].send == nil)
    world.sensors[0].isAccelerometerAvailable = true
    world.binding = 1
    world.wakeFromWorld()
    func check(_ listening: Bool, _ event: String) {
      precondition(world.sensors.filter { !$0.stopped }.count == (listening ? 1 : 0), event)
    }
    check(true, "bound in a key window")
    let early = world.sensors[0].send!
    parent.isHidden = true
    check(false, "hidden")
    parent.isHidden = false
    check(true, "visible")
    window.isKeyWindow = false
    check(false, "resigned key")
    window.isKeyWindow = true
    check(true, "key again")
    world.setFocused(false)
    check(false, "unfocused")
    world.setFocused(true)
    check(true, "focused")
    world.setSuspended(true)
    check(false, "suspended")
    world.setSuspended(false)
    check(true, "resumed")
    world.window = nil
    world.didMoveToWindow()
    check(false, "detached")
    world.window = window
    world.didMoveToWindow()
    check(true, "reattached")
    parent.isHidden = true
    world.binding = 0
    world.drainWorldOutputs()
    precondition(world.devices?.observers == nil, "unbound while hidden")
    parent.isHidden = false
    check(false, "unbound")
    world.binding = 3
    world.drainWorldOutputs()
    check(true, "rebound")
    for sample in samples { early(sample, nil) }
    precondition(world.shakes.isEmpty)
    for sample in samples { world.sensors[0].send!(sample, nil) }
    precondition(world.shakes == [3])
    world.input = Pad()
    world.drainWorldOutputs()
    let next = UIView()
    next.move(to: window)
    world.move(to: next)
    next.isHidden = true
    check(false, "new parent hidden")
    precondition(!world.input!.active)
    next.isHidden = false
    check(true, "new parent visible")
    precondition(world.input!.active)
    let container = UIView()
    container.move(to: window)
    next.move(to: container)
    var moved = false
    DispatchQueue.main.async { moved = true }
    while !moved { _ = RunLoop.main.run(mode: .default, before: .distantFuture) }
    container.isHidden = true
    check(false, "new ancestor hidden")
    precondition(!world.input!.active)
    container.isHidden = false
    check(true, "new ancestor visible")
    precondition(world.input!.active)
    precondition(world.sensors.count == 1, "reuse the motion manager")
    world.binding = 0
    world.drainWorldOutputs()
    check(false, "disabled while visible")
  }
}
