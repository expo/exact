import ObjectiveC
import UIKit

/// The glass that sibling buttons with one `-exact-glass-union` name share (LLP 1053.000.000 D7).
/// UIKit merges glass by distance only, and it draws a disabled button's glass apart. So the
/// buttons give up their own glass, and one view draws the shape around all of them.
private final class GlassUnionView: UIVisualEffectView {
  struct Look: Equatable {
    var clear = false
    var interactive: Bool
    /// `nil` is a capsule.
    var radius: CGFloat?
  }

  /// Holds the buttons in the coordinates of the view that would hold them without the union.
  /// UIKit animates interactive glass only for touches in its subtree.
  let members = GlassUnionMembers()
  private(set) var look: Look?
  private(set) var shape = CGRect.null

  init() {
    super.init(effect: nil)
    contentView.addSubview(members)
  }
  required init?(coder: NSCoder) { nil }

  func draw(_ next: Look) {
    guard look != next else { return }
    look = next
    if #available(iOS 26.0, *) {
      let glass = UIGlassEffect(style: next.clear ? .clear : .regular)
      glass.isInteractive = next.interactive
      effect = glass
      cornerConfiguration = next.radius.map { .corners(radius: .fixed($0)) } ?? .capsule()
    } else {
      effect = UIBlurEffect(style: next.clear ? .systemUltraThinMaterial : .systemThinMaterial)
      clipsToBounds = true
      setNeedsLayout()
    }
  }

  /// A button that comes or goes changes the shape in one move. Layout changes it at once, as it
  /// does the buttons.
  func cover(_ rect: CGRect, moving: Bool) {
    guard shape != rect else { return }
    let first = shape.isNull
    shape = rect
    let place = {
      self.frame = rect
      self.members.frame.origin = CGPoint(x: -rect.minX, y: -rect.minY)
    }
    guard moving, !first, window != nil, !UIAccessibility.isReduceMotionEnabled
    else { return UIView.performWithoutAnimation(place) }
    // The host turns animations off while it applies a revision.
    let enabled = UIView.areAnimationsEnabled
    UIView.setAnimationsEnabled(true)
    defer { UIView.setAnimationsEnabled(enabled) }
    UIView.animate(
      withDuration: 0.5, delay: 0, usingSpringWithDamping: 1, initialSpringVelocity: 0,
      options: [.allowUserInteraction, .beginFromCurrentState], animations: place)
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    if #available(iOS 26.0, *) { return }
    layer.cornerRadius = look?.radius ?? min(bounds.width, bounds.height) / 2
  }

  /// A button's slop can reach past the shape, and the glass between the buttons takes no touch.
  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    guard !isHidden, isUserInteractionEnabled else { return nil }
    for view in members.subviews.reversed() {
      if let hit = view.hitTest(convert(point, to: view), with: event) { return hit }
    }
    return nil
  }

  /// Glass does not answer a touch on a disabled button.
  override func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
    let point = gesture.location(in: self)
    let disabled = members.subviews.contains {
      ($0 as? UIControl)?.isEnabled == false && $0.point(inside: convert(point, to: $0), with: nil)
    }
    return !disabled && super.gestureRecognizerShouldBegin(gesture)
  }
}

private final class GlassUnionMembers: UIView {}

@MainActor private final class GlassUnions {
  /// Buttons join only their siblings, so each row of a list can use the same name.
  struct Key: Hashable {
    let parent: Int64
    let name: String
  }
  var views: [Key: GlassUnionView] = [:]
  var keys: [UInt32: Key] = [:]

  private static let token = NSObject()
  private static let key = UnsafeRawPointer(Unmanaged.passUnretained(token).toOpaque())

  static func on(_ host: SessionView) -> GlassUnions? {
    objc_getAssociatedObject(host, key) as? GlassUnions
  }
  static func make(on host: SessionView) -> GlassUnions {
    if let unions = on(host) { return unions }
    let unions = GlassUnions()
    objc_setAssociatedObject(host, key, unions, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return unions
  }

  /// The union that the scene gives a mounted button. Only `glass` and `clear-glass` can join.
  static func key(_ host: SessionView, _ scene: Snapshot, _ id: UInt32) -> Key? {
    guard host.views[id] is SceneButton, let style = sceneButtonFace(scene, id)?.style,
      style == 9 || style == 11
    else { return nil }
    let name = glassUnionName(scene, id)
    return name.isEmpty ? nil : Key(parent: scene.parent(id), name: name)
  }

  static func close(on host: SessionView) {
    guard let state = on(host) else { return }
    for view in state.views.values { view.removeFromSuperview() }
    objc_setAssociatedObject(host, key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }

  func settle(
    _ host: SessionView, _ scene: Snapshot, _ changed: Set<UInt32>, animated: Bool
  ) {
    var (dirty, moved) = (Set<Key>(), Set<Key>())
    var (joined, left) = ([UInt32](), [UInt32]())
    for id in changed.union(keys.keys.filter { host.views[$0] == nil }) {
      let (old, new) = (keys[id], GlassUnions.key(host, scene, id))
      dirty.formUnion([old, new].compactMap { $0 })
      guard old != new else { continue }
      moved.formUnion([old, new].compactMap { $0 })
      keys[id] = new
      if new == nil { left.append(id) } else { joined.append(id) }
    }
    if !views.isEmpty {
      // Mounting a sibling can change what the shape has to lie above.
      let parents = Set(changed.map { scene.parent($0) })
      dirty.formUnion(views.keys.filter { parents.contains($0.parent) })
    }
    // Restore departing buttons in scene order before placing the remaining shapes.
    for id in left {
      guard let button = host.views[id] else { continue }
      if button.superview is GlassUnionMembers {
        host.mount(id)
        order(button, siblings(scene.parent(id), host, scene), id, host)
      }
      refreshFace(host, id)
    }
    for key in dirty { place(key, host, scene, moving: animated && moved.contains(key)) }
    for id in joined { refreshFace(host, id) }
    for key in dirty where !keys.values.contains(key) {
      views.removeValue(forKey: key)?.removeFromSuperview()
    }
  }

  private func place(
    _ key: Key, _ host: SessionView, _ scene: Snapshot, moving: Bool
  ) {
    let siblings = siblings(key.parent, host, scene)
    let ids = siblings.filter { keys[$0] == key }
    guard let first = ids.first, let button = host.views[first] else { return }
    let union = views[key] ?? GlassUnionView()
    views[key] = union
    if let container = host.placement(first)?.0, container !== union.members {
      union.members.tag = container.tag
      if button.superview === container {
        container.insertSubview(union, belowSubview: button)
      } else {
        container.addSubview(union)
      }
    }
    var (lastView, lastLayer) = ([ObjectIdentifier: UIView](), [ObjectIdentifier: CALayer]())
    for id in ids {
      host.mount(
        id, ordering: true, tail: false, framing: true, lastView: &lastView, lastLayer: &lastLayer)
    }
    if let face = sceneButtonFace(scene, first) {
      union.draw(
        .init(
          clear: face.style == 11,
          interactive: ids.contains { (host.views[$0] as? UIControl)?.isEnabled == true },
          radius: face.cornerStyle == 6 ? CGFloat(face.cornerRadius) : nil))
    }
    let shape = ids.reduce(CGRect.null) { shape, id in
      guard let view = host.views[id], !view.isHidden, view.bounds.size != .zero else {
        return shape
      }
      let size = view.bounds.size
      return shape.union(
        CGRect(
          x: view.center.x - size.width / 2, y: view.center.y - size.height / 2,
          width: size.width, height: size.height))
    }
    union.isHidden = shape.isNull
    if !shape.isNull { union.cover(shape, moving: moving) }
    order(union, siblings, first, host)
  }

  private func siblings(_ parent: Int64, _ host: SessionView, _ scene: Snapshot) -> [UInt32] {
    UInt32(exactly: parent).map { host.paintChildren($0, in: scene) }
      ?? scene.all.filter { scene.parent($0) == parent }
  }

  /// A shape occupies its first button's place. A button that leaves takes its own place back.
  private func order(
    _ view: UIView, _ siblings: [UInt32], _ id: UInt32, _ host: SessionView
  ) {
    guard let container = view.superview, let at = siblings.firstIndex(of: id) else { return }
    let views = container.subviews
    func position(_ id: UInt32) -> Int? {
      host.views[id].flatMap { views.firstIndex(of: $0) }
    }
    guard let own = views.firstIndex(of: view) else { return }
    if let after = siblings[(at + 1)...].lazy.compactMap(position).min(), after < own {
      container.insertSubview(view, belowSubview: views[after])
    } else if let before = siblings[..<at].lazy.compactMap(position).max(), before > own {
      container.insertSubview(view, aboveSubview: views[before])
    }
  }

  private func refreshFace(_ host: SessionView, _ id: UInt32) {
    (host.views[id] as? SceneButton)?.faceSignature = nil
    host.buttonFace(id)
  }
}

@MainActor func settleGlassUnions(
  _ host: SessionView, _ revision: Revision, _ scene: Snapshot, _ placed: Set<UInt32>,
  _ animated: Bool
) {
  let changed = placed.union(glassUnionChanges(revision))
  let unions = GlassUnions.on(host)
  guard unions != nil || changed.contains(where: { GlassUnions.key(host, scene, $0) != nil })
  else { return }
  (unions ?? .make(on: host)).settle(host, scene, changed, animated: animated)
}

@MainActor func closeGlassUnions(_ host: SessionView) { GlassUnions.close(on: host) }

/// Where a button of a union is mounted, given the view that would hold it without one.
@MainActor func glassUnionMount(_ host: SessionView, _ id: UInt32, _ container: UIView) -> UIView {
  guard let unions = GlassUnions.on(host), let key = unions.keys[id],
    let union = unions.views[key], union.superview === container
  else { return container }
  return union.members
}

@MainActor func glassUnionContainer(_ mount: UIView) -> UIView {
  mount is GlassUnionMembers ? mount.superview?.superview?.superview ?? mount : mount
}

/// A glass configuration always draws its glass, so a button of a union takes a plain one with the
/// same insets and ink.
@MainActor func sharedGlassFace(
  _ host: SessionView, _ id: UInt32, _ style: UInt32, _ size: UInt32
) -> UIButton.Configuration? {
  guard GlassUnions.on(host)?.keys[id] != nil else { return nil }
  let own = buttonConfiguration(style: style, size: size)
  var plain = buttonConfiguration(style: 1, size: size)
  plain.contentInsets = own.contentInsets
  // A plain button's title takes the tint, and a glass one's the label color.
  if #available(iOS 26.0, *) { plain.baseForegroundColor = .label }
  return plain
}
