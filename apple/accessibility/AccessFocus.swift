import ObjectiveC
import UIKit

/// Tells the session which of its elements VoiceOver or Switch Control is on (LLP 1172.015 E3).
@MainActor private final class AccessFocus: NSObject {
  static let key = unsafeBitCast(AccessFocus.self, to: UnsafeRawPointer.self)
  private weak var host: SessionView?
  private var told: (node: UInt32, generation: UInt32)?

  init(_ host: SessionView) {
    self.host = host
    super.init()
    let center = NotificationCenter.default
    center.addObserver(
      self, selector: #selector(moved), name: UIAccessibility.elementFocusedNotification,
      object: nil)
    for name in [
      UIAccessibility.voiceOverStatusDidChangeNotification,
      UIAccessibility.switchControlStatusDidChangeNotification,
    ] {
      center.addObserver(self, selector: #selector(switched), name: name, object: nil)
    }
  }

  @objc private func moved(_ note: Notification) {
    report(note.userInfo?[UIAccessibility.focusedElementUserInfoKey])
  }

  /// UIKit names no element when the technology that held one stops.
  @objc private func switched() {
    if !UIAccessibility.isVoiceOverRunning, !UIAccessibility.isSwitchControlRunning { report(nil) }
  }

  private func report(_ element: Any?) {
    guard let host, let scene = host.snapshot else { return }
    let next = node(element, host).flatMap(scene.node)
    guard next?.node != told?.node || next?.generation != told?.generation,
      let target = (next?.node ?? scene.order.first).flatMap(scene.nativeTarget)
    else { return }
    if host.nativeInput(
      target, .accessibilityfocus, value: next == nil ? "none" : "", reportError: false)
    {
      told = next.map { ($0.node, $0.generation) }
    }
  }

  /// The scene node that the element speaks for, or the nearest one around it.
  private func node(_ element: Any?, _ host: SessionView) -> UInt32? {
    var current = element
    var seen = Set<ObjectIdentifier>()
    while let item = current as? UIAccessibilityElement,
      seen.insert(ObjectIdentifier(item)).inserted
    {
      if let id = host.accessObjects.first(where: { $0.value.1 === item })?.key { return id }
      current = item.accessibilityContainer
    }
    var view = current as? UIView
    while let shown = view {
      if let id = UInt32(exactly: shown.tag), host.views[id] === shown { return id }
      if shown is UINavigationBar || shown is UIToolbar {
        return shown.window === host.window ? barNode(host, element) : nil
      }
      view = shown.superview
    }
    return nil
  }
}

// An app with native bars links the concrete overload.
@MainActor @inline(__always) private func barNode<T: UIView>(_: T, _: Any?) -> UInt32? { nil }

/// Runs after each accepted scene, so the first one starts the reports.
@MainActor func watchAccessFocus(_ host: SessionView) {
  guard objc_getAssociatedObject(host, AccessFocus.key) == nil else { return }
  objc_setAssociatedObject(
    host, AccessFocus.key, AccessFocus(host), .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}
