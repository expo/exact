import UIKit

@MainActor private func privatePaste<T>(_: T, _: Snapshot) -> (generation: UInt64, wire: String)? {
  nil
}
@MainActor private func listCopyButton<T>(_: T, _: UInt32, enabled: Bool = true)
  -> ExactSceneNode?
{ nil }

@MainActor private func receivesPaste(_ scene: Snapshot, _ id: UInt32) -> Bool {
  let hints: ExactSceneFieldHints? = scene.row(id, .fieldhints)
  return (hints?.editor_events ?? 0) & 4 != 0
}

@MainActor private func hasMenu(_ scene: Snapshot, _ id: UInt32) -> Bool {
  let menu: ExactSceneContextMenu? = scene.row(id, .contextmenu)
  return menu != nil
}

/// A change in the menu does not touch its list, so a list with a menu always has the responder.
@MainActor func syncListCommands(_ scroll: UIScrollView, _ scene: Snapshot, _ id: UInt32) {
  let current = scroll.subviews.first { $0 is ListCommands } as? ListCommands
  guard let node = scene.node(id), node.kind == SceneKind.scroll.rawValue, scene.role(id) == .list,
    node.flags & SceneFlag.disabled == 0, !scene.inert(id),
    receivesPaste(scene, id) || hasMenu(scene, id)
  else {
    current?.detach()
    return
  }
  if current?.list == id && current?.generation == node.generation { return }
  current?.detach()
  scroll.addSubview(ListCommands(scroll, id, node.generation))
}

@MainActor func resetListCommands(_ scroll: UIScrollView) {
  (scroll.subviews.first { $0 is ListCommands } as? ListCommands)?.detach()
}

/// The responder lives beside the rows so recycling a row cannot move focus.
/// A tap in the empty part of a deck can focus it before its first paste.
private final class ListCommands: UIView, UIGestureRecognizerDelegate {
  let list: UInt32
  let generation: UInt32
  private let tap = UITapGestureRecognizer()

  init(_ scroll: UIScrollView, _ list: UInt32, _ generation: UInt32) {
    self.list = list
    self.generation = generation
    super.init(frame: .zero)
    tap.addTarget(self, action: #selector(focusList))
    tap.cancelsTouchesInView = false
    tap.delegate = self
    scroll.addGestureRecognizer(tap)
  }

  required init?(coder: NSCoder) { nil }

  func detach() {
    tap.view?.removeGestureRecognizer(tap)
    removeFromSuperview()
  }

  func gestureRecognizer(_ gesture: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
    var view = touch.view
    while let target = view, target !== superview {
      if target is UITextInput || target is UIScrollView { return false }
      view = target.superview
    }
    return view === superview
  }

  /// The same tap can select a row by its circle.
  func gestureRecognizer(
    _ gesture: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
  ) -> Bool { other is UITapGestureRecognizer }

  @objc private func focusList() { becomeFirstResponder() }

  /// A list without a command leaves the keyboard to the field that has it. A disabled Copy button
  /// counts, because it can become enabled while the list has the focus.
  override var canBecomeFirstResponder: Bool {
    guard window != nil,
      let scene = ((superview as? UIScrollView)?.delegate as? SessionView)?.snapshot
    else {
      return false
    }
    return receivesPaste(scene, list) || listCopyButton(scene, list, enabled: false) != nil
  }

  private var focusedList: (SessionView, Snapshot)? {
    guard isFirstResponder, let scroll = superview as? UIScrollView,
      let host = scroll.delegate as? SessionView, host.views[list] === scroll,
      let scene = host.snapshot, let node = scene.node(list), node.generation == generation,
      node.flags & SceneFlag.disabled == 0, !scene.inert(list)
    else { return nil }
    return (host, scene)
  }

  override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
    guard let (host, scene) = focusedList else { return false }
    switch action {
    case #selector(paste(_:)): return receivesPaste(scene, list) && UIPasteboard.general.hasStrings
    case #selector(copy(_:)):
      return host.accessState(list) & SceneState.selected != 0 && listCopyButton(scene, list) != nil
    default: return super.canPerformAction(action, withSender: sender)
    }
  }

  override func copy(_ sender: Any?) {
    guard let (host, scene) = focusedList, host.accessState(list) & SceneState.selected != 0,
      let button = listCopyButton(scene, list), let target = scene.nativeTarget(list),
      host.postNativeInput(target, .contextmenu)
    else { return }
    // Capture the keys before dispatching the menu button, as a long press does.
    host.runPosted(shown: true) { [weak self] delivered in
      guard delivered, let self, let (current, live) = self.focusedList,
        let command = listCopyButton(live, self.list), command.node == button.node,
        command.generation == button.generation
      else { return }
      current.dispatchPress(command.node, generation: command.generation, snapshot: live)
    }
  }

  override func paste(_ sender: Any?) {
    guard let (host, scene) = focusedList, receivesPaste(scene, list),
      let target = scene.nativeTarget(list)
    else { return }
    if let items = privatePaste(host, scene) {
      host.nativeInput(target, .paste, request: items.generation, value: items.wire)
    } else if let strings = UIPasteboard.general.strings, !strings.isEmpty {
      host.nativeInput(target, .paste, value: "\0" + strings.joined(separator: "\n"))
    }
  }
}
