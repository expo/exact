import UIKit

private final class TitleButton: UIButton {
  weak var host: SessionView?
  var node: UInt32 = 0
  var generation: UInt32 = 0

  @objc func press() {
    guard isEnabled, let host, let scene = host.snapshot,
      let row: ExactSceneChromeItem = scene.row(node, .chromeitem),
      row.flags & chromeTitleButton != 0, scene.acceptsTarget(node, generation: generation)
    else { return }
    host.dispatchPress(node, generation: generation, snapshot: scene)
  }
}

private final class TitleGroup: UIView, ProjectedTitle {
  var previous: UIView?
  let heading = UILabel()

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
    let buttons = intrinsicContentSize.width - width(heading)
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
func projectTitleGroup(
  _ host: SessionView, _ item: UINavigationItem, _ group: UInt32?, _ scene: Snapshot
) {
  let current = item.titleView as? TitleGroup
  guard let group else {
    if current != nil { setTitleView(item, nil) }
    return
  }
  let view = current ?? TitleGroup()
  view.maximumContentSizeCategory = .extraExtraLarge
  let label = view.heading
  label.text = item.title
  label.font = .preferredFont(forTextStyle: .headline)
  label.adjustsFontForContentSizeCategory = true
  label.accessibilityTraits.insert(.header)
  var children = [UIView]()
  for id in scene.children(group) {
    if scene.row(id, .heading) as ExactSceneHeading? != nil {
      label.accessibilityIdentifier = host.testIdentifier(id)
      children.append(label)
      continue
    }
    guard let row: ExactSceneChromeItem = scene.row(id, .chromeitem),
      row.flags & chromeTitleButton != 0, let node = scene.node(id)
    else { continue }
    let button: TitleButton
    if let old = view.subviews.compactMap({ $0 as? TitleButton }).first(where: {
      $0.node == id && $0.generation == node.generation
    }) {
      button = old
    } else {
      button = TitleButton(type: .system)
      button.node = id
      button.generation = node.generation
      button.host = host
      button.addTarget(button, action: #selector(TitleButton.press), for: .touchUpInside)
    }
    let (text, symbol, name) = decodeChromeItemSpec(host.chromeSideText(.chromeitem, id))
    let image = host.symbolImage(symbol)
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
  view.refit()
  if current == nil {
    view.translatesAutoresizingMaskIntoConstraints = false
    view.frame.size = view.intrinsicContentSize
    setTitleView(item, view)
  }
}
