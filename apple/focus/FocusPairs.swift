import ObjectiveC
import UIKit

/// The editing delegate and the keyboard focus system can report the same move in either order.
/// Keep the visit on the session and hold the loss only until the gain, next input or end of turn.
@MainActor private final class FocusPairs {
  private static let key = unsafeBitCast(FocusPairs.self, to: UnsafeRawPointer.self)

  struct Visit: Equatable {
    let id: UInt32
    let generation: UInt32
    let surface: Bool
    var name: String { "\(id) \(generation)" }
  }

  private var active: Visit?
  private var left: (visit: Visit, event: NativeTarget?)?

  static func of(_ host: SessionView) -> FocusPairs? {
    objc_getAssociatedObject(host, key) as? FocusPairs
  }

  static func change(
    _ host: SessionView, _ id: UInt32, _ event: NativeTarget?, _ kind: SceneNativeEvent,
    surface: Bool = false
  ) {
    guard let node = host.snapshot?.node(id) else { return }
    let visit = Visit(id: id, generation: node.generation, surface: surface)
    if kind == .focus {
      let pairs: FocusPairs
      if let existing = of(host) {
        pairs = existing
      } else {
        pairs = FocusPairs()
        objc_setAssociatedObject(host, key, pairs, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      }
      pairs.enter(host, visit, event)
    } else if let pairs = of(host), pairs.active == visit {
      pairs.active = nil
      pairs.left = (visit, event)
      DispatchQueue.main.async { [weak host] in
        if let host { settleFocusLoss(host) }
      }
    }
  }

  private func enter(_ host: SessionView, _ visit: Visit, _ event: NativeTarget?) {
    guard active != visit else { return }
    // When the gain arrives first, finish the live visit now. Its late loss cannot end this one.
    if let previous = active, let scene = host.snapshot, let node = scene.node(previous.id),
      host.views[previous.id]?.window != nil,
      scene.acceptsTarget(previous.id, generation: previous.generation)
    {
      let heard = !previous.surface && node.flags & SceneFlag.fieldBlur != 0
      left = (previous, heard ? scene.nativeTarget(previous.id) : nil)
    }
    active = visit
    let from = left?.visit.name ?? ""
    settle(host, to: visit.name)
    if let event { host.nativeInput(event, .focus, value: from) }
  }

  func settle(_ host: SessionView, to next: String? = nil) {
    guard let left else { return }
    // A control can already have keyboard focus while its update is still in flight.
    if next == nil, let target = keyboardDestination(host), target.target.node != left.visit.id {
      let id = target.target.node
      let heard = (host.snapshot?.node(id)?.flags ?? 0) & SceneFlag.fieldFocus != 0
      FocusPairs.change(host, id, heard ? target : nil, .focus)
      return
    }
    self.left = nil
    if let event = left.event { host.nativeInput(event, .blur, value: next ?? "") }
  }
}

@MainActor func settleFocusLoss(_ host: SessionView) {
  FocusPairs.of(host)?.settle(host)
}

@MainActor func pairFocus(
  _ host: SessionView, _ id: UInt32, _ target: NativeTarget?, _ kind: SceneNativeEvent
) -> Bool {
  FocusPairs.change(host, id, target, kind)
  return true
}

/// A key surface can be the other element, but receives no focus event of its own.
@MainActor func surfaceFocus(_ host: SessionView, _ view: UIView, _ entered: Bool) {
  guard view.isFirstResponder, let id = UInt32(exactly: view.tag), host.views[id] === view else {
    return
  }
  FocusPairs.change(host, id, nil, entered ? .focus : .blur, surface: true)
}

@inline(__always) private func keyboardDestination<T>(_: T) -> NativeTarget? { nil }
