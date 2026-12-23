import UIKit

/// UIKit owns the pop-up indicator and menu transition. The scene owns the selection.
final class SceneSelect: UIButton {
  weak var host: SessionView?
  fileprivate var faceDirection: UIUserInterfaceLayoutDirection?

  func removeOptions() {
    changesSelectionAsPrimaryAction = false
    showsMenuAsPrimaryAction = false
    menu = nil
    configurationUpdateHandler = nil
    configuration = nil
    faceDirection = nil
    setTitle(nil, for: .normal)
  }
}

extension SessionView {
  func resetRecycledSelect(_ view: UIView) {
    (view as? SceneSelect)?.removeOptions()
  }

  private func pick(_ id: UInt32, _ value: String, from menu: UIMenu) {
    let reconcile = { [weak self] in
      guard let self, (self.views[id] as? SceneSelect)?.menu === menu else { return }
      self.syncSelectFace(id)
    }
    // Even without a post, UIKit finishes selecting the action before we can restore the face.
    guard deliverSelectValue(id, value) else { return DispatchQueue.main.async(execute: reconcile) }
    runPosted(shown: true) { [weak self] delivered in
      guard !delivered, let held = self?.acknowledgement else { return reconcile() }
      // The previous frame's acknowledgement posts the take that can commit this pick.
      let observer = CFRunLoopObserverCreateWithHandler(
        nil, CFRunLoopActivity.beforeWaiting.rawValue, true, CFRunLoopObserverGetOrder(held) + 1
      ) { observer, _ in
        guard !CFRunLoopObserverIsValid(held) else { return }
        CFRunLoopObserverInvalidate(observer)
        DispatchQueue.main.async(execute: reconcile)
      }
      CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
    }
  }

  func syncSelectFace(_ id: UInt32) {
    guard let snapshot, let select = views[id] as? SceneSelect, let node = snapshot.node(id) else {
      return
    }
    let current = snapshot.text(id)
    let options = snapshot.children(id).map { child in
      let label = snapshot.text(child)
      let explicit: ExactSceneLabel? = snapshot.row(child, .label)
      let value = explicit == nil ? label : snapshot.name(child)
      let disabled = (snapshot.node(child)?.flags ?? 0) & SceneFlag.disabled != 0
      return (label: label.isEmpty ? value : label, value: value, disabled: disabled)
    }
    select.isEnabled = node.flags & SceneFlag.disabled == 0 && !snapshot.inert(id)
    var chosen = options.firstIndex { $0.value.utf8.elementsEqual(current.utf8) }
    if chosen == nil && current.isEmpty {
      chosen = options.firstIndex { !$0.disabled } ?? options.indices.first
    }
    let actions = options.enumerated().map { index, option in
      UIAction(
        title: option.label, attributes: option.disabled ? .disabled : [],
        state: index == chosen ? .on : .off
      ) { [weak self] action in
        // A menu can finish dismissing after the control was reused.
        guard !option.disabled, let self, let button = self.views[id] as? SceneSelect,
          button.isEnabled, let menu = button.menu,
          menu.children.contains(where: { ($0 as? UIAction)?.identifier == action.identifier })
        else { return }
        self.pick(id, option.value, from: menu)
      }
    }
    select.semanticContentAttribute =
      node.flags & SceneFlag.layoutRtl != 0 ? .forceRightToLeft : .unspecified
    let direction = select.effectiveUserInterfaceLayoutDirection
    let style: ExactSceneTextStyle? = snapshot.row(id, .textstyle)
    let alignment = style?.alignment ?? 0
    let position: NSTextAlignment = alignment == 0 ? .natural : textAlignment(alignment - 1)
    switch position {
    case .left: select.contentHorizontalAlignment = .left
    case .right: select.contentHorizontalAlignment = .right
    case .center: select.contentHorizontalAlignment = .center
    default: select.contentHorizontalAlignment = .leading
    }

    var face = UIButton.Configuration.plain()
    if !actions.isEmpty { face.indicator = .popup }
    let edges: ExactSceneFieldInsets = snapshot.row(id, .fieldinsets) ?? .init()
    let rtl = direction == .rightToLeft
    face.contentInsets = NSDirectionalEdgeInsets(
      top: CGFloat(edges.top), leading: CGFloat(rtl ? edges.right : edges.left),
      bottom: CGFloat(edges.bottom), trailing: CGFloat(rtl ? edges.left : edges.right))
    face.titleLineBreakMode = .byTruncatingTail
    face.title = chosen.map { options[$0].label } ?? current
    let ink: ExactSceneTextColour? = snapshot.row(id, .textcolour)
    face.baseForegroundColor = ink.map { packedControlColour($0.light, $0.dark) }
    if let size = snapshot.font(id) {
      let body = UIFont.preferredFont(forTextStyle: .body, compatibleWith: traitCollection)
      let font = body.withSize(CGFloat(size))
      face.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { attributes in
        var result = attributes
        result.font = font
        return result
      }
    }
    // UIKit can retain the previous title and indicator positions across configuration updates.
    var handler: UIButton.ConfigurationUpdateHandler?
    if select.faceDirection != direction
      || select.configuration?.contentInsets != face.contentInsets
    {
      handler = select.configurationUpdateHandler
      select.configurationUpdateHandler = nil
      select.configuration = nil
      select.faceDirection = direction
    }
    // UIKit requires a valid action while automatic selection is on.
    if chosen == nil {
      select.changesSelectionAsPrimaryAction = false
      select.setTitle(current, for: .normal)
    }
    select.configuration = face
    select.showsMenuAsPrimaryAction = !actions.isEmpty
    select.menu = actions.isEmpty ? nil : UIMenu(children: actions)
    select.changesSelectionAsPrimaryAction = chosen != nil
    select.titleLabel?.textAlignment = position
    if let handler {
      select.configurationUpdateHandler = handler
      select.setNeedsUpdateConfiguration()
    }
  }
}
