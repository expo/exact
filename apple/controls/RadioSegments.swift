import UIKit

@inline(__always) private func hasLeafClip(_: some UIView) -> Bool { false }

@MainActor func applyRadioGroups(
  _ host: SessionView, _ scene: Snapshot, _ whole: Bool, _ removed: [UInt32], _ changed: Set<UInt32>
) {
  host.radioGroups.apply(host, scene, whole, removed, changed)
}

@MainActor func refreshRadioGroups(_ host: SessionView) {
  host.radioGroups.refresh()
}

@MainActor func flushRadioHeights(_ host: SessionView) {
  host.radioGroups.report(host)
}

/// The natural height of the picker over one mounted button. Zero returns the button to its own.
struct RadioHeight {
  let node: UInt32
  let generation: UInt32
  let height: Float
}

// Links.swift supplies the overload for a session whose layout takes these heights.
// False asks for another attempt.
@MainActor @inline(__always) private func sendRadioHeights(
  _: some UIView, _: UnsafeMutableRawPointer, _: UInt64, _: [RadioHeight]
) -> Bool? { nil }

// The group can be viewless. Keep the control beside the buttons in their
// mounted coordinate space and leave their accessibility elements in place.
@MainActor final class RadioGroups {
  private var groups: [UInt32: RadioSegments] = [:]
  private var sent: [UInt32: RadioHeight] = [:]
  private var pending: [UInt32: RadioHeight] = [:]
  private struct Tall: Equatable {
    let sizes: [CGSize]
    let height: CGFloat
  }
  // A shorter row can leave unequal buttons that no longer join. Such a group keeps the height
  // of its buttons until their sizes or the picker change, or it would join and split forever.
  // The value is nil from the split until the buttons join again.
  private var uneven: [UInt32: Tall?] = [:]
  private var session: UInt64 = 0
  private var posted = false
  private var refusals = 0

  func apply(
    _ host: SessionView, _ scene: Snapshot, _ whole: Bool, _ removed: [UInt32],
    _ changed: Set<UInt32>
  ) {
    var dirty = whole ? Set(groups.keys) : Set<UInt32>()
    if session != scene.header.session {
      session = scene.header.session
      sent.removeAll()
      pending.removeAll()
      uneven.removeAll()
    }
    for id in removed {
      if groups[id] != nil { dirty.insert(id) }
      sent[id] = nil
      pending[id] = nil
      uneven.removeValue(forKey: id)
    }
    for id in changed {
      if groups[id] != nil || scene.role(id) == .radiogroup { dirty.insert(id) }
      if let parent = UInt32(exactly: scene.parent(id)), scene.role(parent) == .radiogroup {
        dirty.insert(parent)
      }
    }
    for id in dirty {
      let items = buttons(host, scene, id)
      #if DEVELOPMENT
        scene.reportSegments(id, joined: !items.isEmpty)
      #endif
      if let old = groups[id], !old.matches(items) {
        groups[id] = nil
        if old.hasUnevenButtons, old.ids.contains(where: { sent[UInt32($0)] != nil }) {
          uneven.updateValue(nil, forKey: id)
        }
        queue(old, scene, height: 0)
        if !host.keepsDepartingAttachment(old.layer) { old.detach() }
      }
      guard let last = items.last, let owner = last.superview else { continue }
      // The natural height follows the traits of the owner.
      if let control = groups[id] {
        owner.insertSubview(control, aboveSubview: last)
        control.update()
      } else {
        let control = RadioSegments(items, group: id)
        groups[id] = control
        owner.insertSubview(control, aboveSubview: last)
        UIView.performWithoutAnimation { control.update() }
      }
      refusals = 0
      if let control = groups[id] { measure(control, scene) }
    }
    post(host)
  }

  func resized(_ control: RadioSegments, _ host: SessionView) {
    guard let scene = host.snapshot, groups[control.group] === control else { return }
    measure(control, scene)
    post(host)
  }

  private func measure(_ control: RadioSegments, _ scene: Snapshot) {
    let id = control.group
    let height = control.naturalHeight
    if let held = uneven[id] {
      let tall = Tall(sizes: control.buttonSizes, height: height)
      if held == nil || held == tall {
        uneven.updateValue(tall, forKey: id)
        return
      }
      uneven.removeValue(forKey: id)
    }
    queue(control, scene, height: Float(height))
  }

  private func queue(_ control: RadioSegments, _ scene: Snapshot, height: Float) {
    for case let id? in control.ids.map({ UInt32(exactly: $0) }) {
      pending[id] = nil
      guard let generation = scene.node(id)?.generation else { continue }
      let known = sent[id].flatMap { $0.generation == generation ? $0.height : nil } ?? 0
      if known != height {
        pending[id] = RadioHeight(node: id, generation: generation, height: height)
      }
    }
  }

  private func post(_ host: SessionView, after delay: Double = 0) {
    guard !posted, !pending.isEmpty else { return }
    posted = true
    DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self, weak host] in
      guard let self, let host else { return }
      self.posted = false
      self.report(host)
    }
  }

  func report(_ host: SessionView) {
    guard !pending.isEmpty, let raw = host.session else { return }
    // A block queued at once would keep the run loop from acknowledging this revision.
    guard host.acknowledgement == nil, !host.applyingRevision, !host.publication.unapplied else {
      return post(host, after: 1 / 60)
    }
    let rows = Array(pending.values)
    guard let accepted = sendRadioHeights(host, raw, session, rows) else {
      pending.removeAll()
      return
    }
    // A full queue drains. Stop asking a session that has ended.
    guard accepted else {
      refusals += 1
      if refusals < 20 { post(host, after: 0.05) }
      return
    }
    refusals = 0
    pending.removeAll()
    for row in rows { sent[row.node] = row.height == 0 ? nil : row }
    host.take()
  }

  private func buttons(_ host: SessionView, _ scene: Snapshot, _ id: UInt32) -> [SceneButton] {
    func plain(_ id: UInt32) -> Bool {
      guard let n = scene.node(id),
        n.flags
          & (SceneFlag.nativeHover | SceneFlag.nativeContextMenu | SceneFlag.fieldKey
            | SceneFlag.keyCapture) == 0
      else { return false }
      return scene.row(id, .paint) as ExactScenePaint? == nil
        && scene.row(id, .cliprect) as ExactSceneClipRect? == nil
    }
    guard scene.role(id) == .radiogroup, plain(id),
      host.accessState(id) & (SceneState.customSegments | SceneState.vertical) == 0
    else { return [] }

    var items: [SceneButton] = []
    var hasSelection = false
    for child in scene.children(id) {
      // An absolute decorative divider can share the row without taking a segment.
      if let node = scene.node(child), node.kind == SceneKind.box.rawValue,
        node.flags & (SceneFlag.pressable | SceneFlag.focusable) == 0,
        scene.childCount(child) == 0, scene.role(child) == .none, scene.name(child).isEmpty,
        host.views[child]?.isUserInteractionEnabled != true
      {
        continue
      }
      guard scene.role(child) == .radio, plain(child),
        let button = host.views[child] as? SceneButton, button.superview != nil,
        !button.isHidden, !button.bounds.isEmpty, !hasLeafClip(button),
        button.faceSignature?.face.map({
          $0.style == 0 && $0.cornerStyle == 0
            && $0.flags & ((1 << 4) | (1 << 5)) == 0 && $0.tintPair == nil
        }) ?? true,
        button.configuration?.image == nil, button.currentImage == nil,
        button.transform.isIdentity, button.alpha == 1,
        let title = button.configuration?.title ?? button.currentTitle, !title.isEmpty,
        let label = scene.firstChild(child, only: true),
        scene.node(label)?.kind == SceneKind.text.rawValue, scene.childCount(label) == 0
      else { return [] }
      if button.isSelected {
        guard !hasSelection else { return [] }
        hasSelection = true
      }
      if let previous = items.last {
        let a = previous.frame
        let b = button.frame
        guard previous.segmentSize == button.segmentSize, previous.superview === button.superview,
          a.minY == b.minY, a.height == b.height,
          min(abs(a.maxX - b.minX), abs(b.maxX - a.minX)) < 1,
          items.count == 1 || (items[0].frame.minX < a.minX) == (a.minX < b.minX)
        else { return [] }
      }
      items.append(button)
    }
    return items.count >= 2 ? items : []
  }

  func refresh() {
    for control in groups.values { control.update() }
  }

  func dispose() {
    for control in groups.values { control.detach() }
    groups.removeAll()
    sent.removeAll()
    pending.removeAll()
    uneven.removeAll()
  }
}

extension SceneButton {
  fileprivate var segmentSize: UInt32 {
    let size = faceSignature?.face?.controlSize ?? 0
    return size == 0 ? 3 : size
  }
}

private final class SegmentMask: CALayer {}

@MainActor func radioHit(_ button: SceneButton, _ point: CGPoint) -> Bool {
  guard button.layer.mask is SegmentMask, let owner = button.superview else { return false }
  let extra = max(0, (44 - button.bounds.height) / 2)
  guard button.bounds.insetBy(dx: 0, dy: -extra).contains(point) else { return false }
  let location = button.convert(point, to: owner)
  return !owner.subviews.contains {
    $0 !== button && $0 is UIControl && !$0.isHidden && $0.isUserInteractionEnabled
      && $0.frame.contains(location)
  }
}

final class RadioSegments: RepeatTapSegments {
  let group: UInt32
  private let buttons: [SceneButton]
  let ids: [Int]
  private let masks: [CALayer]

  init(_ items: [SceneButton], group: UInt32) {
    self.group = group
    buttons = items
    ids = items.map(\.tag)
    masks = items.map { _ in SegmentMask() }
    super.init(frame: .zero)
    applySegmentAccent(self)
    for (index, button) in items.enumerated() {
      insertSegment(
        withTitle: button.configuration?.title ?? button.currentTitle, at: index, animated: false)
    }
    accessibilityElementsHidden = true
    isAccessibilityElement = false
    addTarget(self, action: #selector(choose), for: .valueChanged)
  }
  required init?(coder: NSCoder) { fatalError("built in code") }

  func matches(_ items: [SceneButton]) -> Bool {
    buttons.elementsEqual(items, by: ===) && ids.elementsEqual(items.lazy.map(\.tag))
  }

  // UIKit has no controlSize. The large and extra-large pickers measure 48 points.
  var naturalHeight: CGFloat {
    buttons[0].segmentSize >= 4 ? 48 : intrinsicContentSize.height
  }

  var buttonSizes: [CGSize] { buttons.map(\.frame.size) }

  /// Whether buttons of one size have different frames.
  var hasUnevenButtons: Bool {
    let first = buttons[0]
    return buttons.allSatisfy { $0.segmentSize == first.segmentSize }
      && buttons.contains {
        $0.frame.height != first.frame.height || $0.frame.minY != first.frame.minY
      }
  }

  override func traitCollectionDidChange(_ previous: UITraitCollection?) {
    super.traitCollectionDidChange(previous)
    guard previous?.preferredContentSizeCategory != traitCollection.preferredContentSizeCategory,
      superview != nil, let host = buttons[0].host
    else { return }
    update()
    host.radioGroups.resized(self, host)
  }

  func detach() {
    removeTarget(self, action: #selector(choose), for: .valueChanged)
    if isTracking { cancelTracking(with: nil) }
    for (button, mask) in zip(buttons, masks) where button.layer.mask === mask {
      button.layer.mask = nil
    }
    removeFromSuperview()
  }

  private func restoreSelection() {
    let selection = buttons.firstIndex(where: { $0.isSelected }) ?? UISegmentedControl.noSegment
    if selectedSegmentIndex != selection { selectedSegmentIndex = selection }
  }

  @objc private func choose() {
    let index = selectedSegmentIndex
    restoreSelection()
    guard superview != nil, buttons.indices.contains(index), isEnabledForSegment(at: index) else {
      return
    }
    let button = buttons[index]
    guard button.tag == ids[index], let host = button.host, let scene = host.snapshot,
      button.superview === superview,
      button.isEnabled, button.isUserInteractionEnabled, let id = UInt32(exactly: button.tag),
      host.views[id] === button, scene.parent(id) == Int64(group),
      scene.role(group) == .radiogroup, scene.role(id) == .radio
    else { return }
    button.sendActions(for: .touchUpInside)
  }

  func update() {
    guard let first = buttons.first, let last = buttons.last else { return }
    isUserInteractionEnabled = buttons.contains { $0.isUserInteractionEnabled }
    let row = first.frame.union(last.frame)
    semanticContentAttribute =
      first.frame.minX > last.frame.minX ? .forceRightToLeft : .forceLeftToRight
    layer.zPosition = last.layer.zPosition
    for (i, button) in buttons.enumerated() {
      if button.layer.mask !== masks[i] { button.layer.mask = masks[i] }
      let title = button.configuration?.title ?? button.currentTitle
      if titleForSegment(at: i) != title {
        setTitle(title, forSegmentAt: i)
      }
      if widthForSegment(at: i) != button.frame.width {
        setWidth(button.frame.width, forSegmentAt: i)
      }
      let enabled = button.isEnabled
      if isEnabledForSegment(at: i) != enabled { setEnabled(enabled, forSegmentAt: i) }
    }
    restoreSelection()
    let height = min(row.height, naturalHeight)
    frame = CGRect(x: row.minX, y: row.midY - height / 2, width: row.width, height: height)
  }
}
