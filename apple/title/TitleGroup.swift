import UIKit

private final class TitleButton: UIButton {
  weak var host: SessionView?
  var route: UInt32 = 0
  var node: UInt32 = 0
  var generation: UInt32 = 0

  @objc func press() {
    guard isEnabled, let host, let scene = host.snapshot,
      let row: ExactSceneChromeItem = scene.row(node, .chromeitem),
      row.route == route, let group = superview as? TitleGroup,
      let entry = host.entryByNode[route],
      host.controllers[entry.visit]?.navigationItem.titleView === group,
      row.flags & chromeTitleButton != 0, scene.acceptsTarget(node, generation: generation)
    else { return }
    host.dispatchPress(node, generation: generation, snapshot: scene)
  }
}

private final class TitleGroup: UIView, ProjectedTitle {
  var previous: UIView?
  let heading = UILabel()
  var headingNode: UInt32?

  override var intrinsicContentSize: CGSize {
    CGSize(width: subviews.reduce(0) { $0 + width($1) }, height: 44)
  }

  private func width(_ view: UIView) -> CGFloat {
    let w = ceil(view.intrinsicContentSize.width)
    return view === heading ? max(0, w) : max(44, w + 12)
  }

  override func sizeThatFits(_ size: CGSize) -> CGSize {
    CGSize(width: min(size.width, intrinsicContentSize.width), height: min(size.height, 44))
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    let buttons = subviews.reduce(CGFloat.zero) { $1 === heading ? $0 : $0 + width($1) }
    let scale = min(1, bounds.width / max(1, buttons))
    var x = max(0, (bounds.width - intrinsicContentSize.width) / 2)
    for view in subviews {
      let w =
        view === heading ? min(width(view), max(0, bounds.width - buttons)) : width(view) * scale
      view.frame = CGRect(x: x, y: 0, width: w, height: min(44, bounds.height))
      x += w
    }
  }

  override func traitCollectionDidChange(_ old: UITraitCollection?) {
    super.traitCollectionDidChange(old)
    if old?.preferredContentSizeCategory != traitCollection.preferredContentSizeCategory {
      refit()
    }
  }

  func refit() {
    invalidateIntrinsicContentSize()
    setNeedsLayout()
    superview?.setNeedsLayout()
  }
}

@MainActor
func updateTitleButtonIdentifier(_ host: SessionView, _ id: UInt32, _ identifier: String?) {
  if host.snapshot?.row(id, .heading) as ExactSceneHeading? != nil {
    for controller in host.controllers.values {
      if let view = controller.navigationItem.titleView as? TitleGroup, view.headingNode == id {
        view.heading.accessibilityIdentifier = identifier
      }
    }
    return
  }
  guard let row: ExactSceneChromeItem = host.snapshot?.row(id, .chromeitem),
    row.flags & chromeTitleButton != 0, let entry = host.entryByNode[row.route],
    let view = host.controllers[entry.visit]?.navigationItem.titleView as? TitleGroup
  else { return }
  for case let button as TitleButton in view.subviews where button.node == id {
    button.accessibilityIdentifier = identifier
  }
}

@MainActor
func updateTitleGroupStyle(_ item: UINavigationItem) {
  guard let view = item.titleView as? TitleGroup else { return }
  let attributes = item.standardAppearance?.titleTextAttributes
  view.heading.font =
    attributes?[.font] as? UIFont
    ?? .preferredFont(forTextStyle: .headline, compatibleWith: view.traitCollection)
  view.heading.textColor = attributes?[.foregroundColor] as? UIColor ?? .label
  view.tintColor = attributes?[.foregroundColor] as? UIColor
  view.refit()
}

@MainActor
func syncTitleGroup(_ host: SessionView, _ c: UIViewController, _ node: UInt32) {
  guard let scene = host.snapshot, let row = host.chrome(node), row.bar != 2, row.header != 0 else {
    return
  }
  for group in scene.children(row.header)
  where !scene.displayNone(group) && scene.role(group) == .group {
    for id in scene.children(group) where !scene.displayNone(id) {
      if let button: ExactSceneChromeItem = scene.row(id, .chromeitem),
        button.route == node, button.header == row.header, button.flags & chromeTitleButton != 0
      {
        projectTitleGroup(host, c, group, scene)
        return
      }
    }
  }
  projectTitleGroup(host, c, nil, scene)
}

@MainActor
func projectTitleGroup(
  _ host: SessionView, _ c: UIViewController, _ group: UInt32?, _ scene: Snapshot
) {
  let item = c.navigationItem
  let current = item.titleView as? TitleGroup
  if item.titleView is any ProjectedTitle,
    item.titleView is UISegmentedControl || item.titleView is UIImageView
  {
    return
  }
  guard let group, !scene.displayNone(group), !arrangementOwnsBar(host, c) else {
    if current != nil { setTitleView(item, nil) }
    return
  }
  let view = current ?? TitleGroup()
  view.maximumContentSizeCategory = .extraExtraLarge
  view.headingNode = nil
  let label = view.heading
  label.text = item.title
  label.adjustsFontForContentSizeCategory = true
  label.accessibilityTraits.insert(.header)
  var children = [UIView]()
  for id in scene.children(group) where !scene.displayNone(id) {
    if scene.row(id, .heading) as ExactSceneHeading? != nil {
      view.headingNode = id
      label.accessibilityIdentifier = host.testIdentifier(id)
      children.append(label)
      continue
    }
    guard let row: ExactSceneChromeItem = scene.row(id, .chromeitem),
      row.flags & chromeTitleButton != 0, let node = scene.node(id)
    else { continue }
    let button: TitleButton
    if let old = view.subviews.compactMap({ $0 as? TitleButton }).first(where: {
      $0.route == row.route && $0.node == id && $0.generation == node.generation
    }) {
      button = old
    } else {
      button = TitleButton(type: .system)
      button.route = row.route
      button.node = id
      button.generation = node.generation
      button.host = host
      button.addTarget(button, action: #selector(TitleButton.press), for: .touchUpInside)
    }
    let (text, symbol, name) = decodeChromeItemSpec(host.chromeSideText(.chromeitem, id))
    let image = host.symbolImage(symbol, points: 22)
    button.setImage(image, for: .normal)
    button.setTitle(image == nil ? text : nil, for: .normal)
    button.accessibilityLabel = name.isEmpty ? text : name
    button.accessibilityIdentifier = host.testIdentifier(id)
    button.isEnabled = row.flags & 2 == 0
    children.append(button)
  }
  if children != view.subviews {
    for old in view.subviews where !children.contains(old) { old.removeFromSuperview() }
    for child in children { view.addSubview(child) }
    view.accessibilityElements = children
  }
  if current == nil {
    view.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    view.translatesAutoresizingMaskIntoConstraints = false
    setTitleView(item, view)
  }
  updateTitleGroupStyle(item)
  if current == nil { view.frame.size = view.intrinsicContentSize }
}
