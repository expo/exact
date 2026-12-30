import UIKit

@_cdecl("exact_uikit_switch_metrics")
@MainActor public func exactUIKitSwitchMetrics(_ out: UnsafeMutablePointer<ExactSceneMetrics>) {
  let size = UISwitch().sizeThatFits(.zero)
  out.pointee.width = Float(size.width)
  out.pointee.height = Float(size.height)
}

/// Native `UISwitch` presenting `input type="checkbox" switch` (`SceneKind.switch`, `P9`).
final class SceneSwitch: UISwitch {
  weak var host: SessionView?
  var node: UInt32?
  private var widthWarning = SwitchWidthWarning()

  convenience init() {
    self.init(frame: .zero)
    addTarget(self, action: #selector(toggled), for: .valueChanged)
    addSurround()
  }

  // UIKit can draw the switch wider than intrinsicContentSize.
  override var frame: CGRect {
    get { super.frame }
    set {
      let size = sizeThatFits(.zero)
      widthWarning.check(node, allocated: newValue.width, native: size.width)
      super.frame = CGRect(
        x: newValue.midX - size.width / 2, y: newValue.midY - size.height / 2,
        width: size.width, height: size.height)
    }
  }

  override func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
    super.point(inside: point, with: event) || takesBeside(point, with: event)
  }

  /// UIKit's own switch traits read the state as on or off, and dimmed while disabled.
  override var accessibilityTraits: UIAccessibilityTraits {
    get { super.accessibilityTraits }
    set {}
  }

  /// An authored accent can change on an ancestor alone; its scope sets that ancestor's tint.
  override func tintColorDidChange() {
    super.tintColorDidChange()
    if let host, let node { host.syncSwitchAccent(node) }
  }

  @objc private func toggled() {
    guard let host, let node else { return }
    host.deliverSwitch(node, isOn)
  }
}

extension SessionView {
  func syncSwitchFace(_ id: UInt32) {
    guard let snapshot, let toggle = views[id] as? SceneSwitch else { return }
    // A recycled switch can gain or lose the press that follows valueChanged.
    let control: ExactSceneFormControl? = snapshot.row(id, .formcontrol)
    bindTogglePress(toggle, control?.flags ?? 0)
    let authored: ExactSceneAuthored? = snapshot.row(id, .authored)
    let on = (authored?.state ?? 0) & SceneState.checked != 0
    if toggle.isOn != on { toggle.setOn(on, animated: toggle.node == id && toggle.window != nil) }
    toggle.node = id
    syncSwitchAccent(id)
  }

  func syncSwitchAccent(_ id: UInt32) {
    guard let snapshot, let toggle = views[id] as? SceneSwitch else { return }
    toggle.onTintColor = switchAccent(snapshot, id)
  }

  func deliverSwitch(_ id: UInt32, _ on: Bool) {
    deliverToggle(id, on) { [weak self] in self?.syncSwitchFace(id) }
  }
}
