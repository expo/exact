import UIKit

@MainActor func applyBarPriority(_ item: UIBarButtonItem, _ flags: UInt32) {
  if #available(iOS 27.0, *) {
    item.visibilityPriority =
      switch flags >> 21 & 3 {
      case 1: .low
      case 2: .high
      default: .standard
      }
  } else if flags & (1 << 6) == 0 {
    objc_setAssociatedObject(item, priorityKey, flags >> 21 & 3, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
}

private var priorityKey: UnsafeRawPointer {
  unsafeBitCast(BarFit.self, to: UnsafeRawPointer.self)
}

@MainActor func fitBarPriorities(_ bar: UINavigationBar) {
  if #available(iOS 27, *) { return }
  let current = objc_getAssociatedObject(bar, priorityKey) as? BarFit
  guard let item = bar.topItem,
    ((item.leadingButtons ?? []) + (item.trailingButtons ?? [])).contains(where: {
      (objc_getAssociatedObject($0, priorityKey) as? UInt32 ?? 0) != 0
    })
  else {
    current?.restore()
    current?.removeFromSuperview()
    objc_setAssociatedObject(bar, priorityKey, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return
  }
  let fit = current ?? BarFit()
  if current == nil {
    fit.isUserInteractionEnabled = false
    fit.translatesAutoresizingMaskIntoConstraints = false
    if #available(iOS 17, *) {
      fit.registerForTraitChanges([
        UITraitPreferredContentSizeCategory.self, UITraitLayoutDirection.self,
        UITraitLegibilityWeight.self,
      ]) {
        (view: BarFit, _: UITraitCollection) in
        if let bar = view.superview as? UINavigationBar, let item = bar.topItem {
          view.measure(bar, item)
        }
      }
    }
    bar.addSubview(fit)
    let guide = bar.layoutMarginsGuide
    NSLayoutConstraint.activate([
      fit.leadingAnchor.constraint(equalTo: guide.leadingAnchor),
      fit.trailingAnchor.constraint(equalTo: guide.trailingAnchor),
      fit.topAnchor.constraint(equalTo: bar.topAnchor),
      fit.heightAnchor.constraint(equalToConstant: 1),
    ])
    objc_setAssociatedObject(bar, priorityKey, fit, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
  fit.measure(bar, item)
}

// In a split, UIKit can keep a full-width bar and move its margins. Follow
// the guide so a drag compares cached widths even when the bounds stay fixed.
private final class BarFit: UIView {
  private struct Button {
    let item: UIBarButtonItem
    let width: CGFloat
    let priority: UInt32?
    let trailing: Bool
  }

  private weak var owner: UINavigationItem?
  private var buttons: [Button] = []
  private var titleWidth: CGFloat = 0
  private var pinned: CGFloat = 0
  private var collapsed: [UIBarButtonItem] = []
  private weak var destination: UIBarButtonItem?
  private var original: UIDeferredMenuElement?
  private var provider: UIDeferredMenuElement?

  override func layoutSubviews() {
    super.layoutSubviews()
    if let bar = superview as? UINavigationBar, let owner, owner === bar.topItem {
      arrange(bar, owner)
    }
  }

  func measure(_ bar: UINavigationBar, _ item: UINavigationItem) {
    if owner !== item || (provider != nil && item.additionalOverflowItems !== provider) {
      restore()
    }
    owner = item
    let traits = bar.traitCollection
    let font = UIFont.preferredFont(forTextStyle: .body, compatibleWith: traits)
    func width(_ button: UIBarButtonItem) -> CGFloat {
      if let view = button.customView { return max(44, view.intrinsicContentSize.width) }
      let content =
        button.image?.size.width
        ?? ((button.title ?? "") as NSString).size(
          withAttributes: [.font: font]).width
      return max(44, button.width, ceil(content) + 20)
    }
    if let title = item.titleView {
      titleWidth = title.intrinsicContentSize.width
      if titleWidth < 0 {
        titleWidth = title.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize).width
      }
    } else {
      var attributes = bar.standardAppearance.titleTextAttributes.merging(
        bar.titleTextAttributes ?? [:]
      ) { _, value in value }
      let face = attributes[.font] as? UIFont
      if let style = face?.fontDescriptor.object(forKey: .textStyle) as? UIFont.TextStyle {
        attributes[.font] = UIFont.preferredFont(forTextStyle: style, compatibleWith: traits)
      } else if face == nil {
        attributes[.font] = UIFont.preferredFont(forTextStyle: .headline, compatibleWith: traits)
      }
      titleWidth = ceil(((item.title ?? "") as NSString).size(withAttributes: attributes).width)
    }
    pinned = item.pinnedTrailingGroup?.barButtonItems.map(width).reduce(0, +) ?? 0
    buttons = []
    for trailing in [false, true] {
      for button in (trailing ? item.trailingButtons : item.leadingButtons) ?? [] {
        if button.isHidden && !collapsed.contains(button) { continue }
        let priority = objc_getAssociatedObject(button, priorityKey) as? UInt32
        buttons.append(
          Button(item: button, width: width(button), priority: priority, trailing: trailing))
      }
    }
    arrange(bar, item)
  }

  private func arrange(_ bar: UINavigationBar, _ item: UINavigationItem) {
    let available = bar.layoutMarginsGuide.layoutFrame.width
    guard available > 0 else { return }
    let room = (available - titleWidth) / 2 - 8
    let more = provider == nil ? item.additionalOverflowItems : original
    let menu =
      more == nil
      ? buttons.first {
        $0.priority == 2 && $0.item.isEnabled && $0.item.menu != nil && $0.item.primaryAction == nil
      }?.item : nil
    var leading: CGFloat = 0
    var trailing = pinned + (more == nil ? 0 : 44)
    for button in buttons {
      if button.trailing { trailing += button.width } else { leading += button.width }
    }
    var overflow: [UIBarButtonItem] = []
    let high = buttons.contains { $0.priority == 2 }
    for rank: UInt32 in high ? [1, 0] : [1] {
      for button in buttons.reversed() where button.priority == rank {
        let action = button.item
        guard (button.trailing ? trailing : leading) > room,
          action.primaryAction != nil || action.menu != nil,
          action.customView == nil
        else { continue }
        if overflow.isEmpty && menu == nil && more == nil { trailing += 44 }
        overflow.append(action)
        if button.trailing { trailing -= button.width } else { leading -= button.width }
      }
    }
    if more == nil && menu == nil && overflow.count == 1,
      let only = buttons.first(where: { $0.item === overflow[0] }),
      only.trailing && only.width <= 44
    {
      // Replacing a single icon with More would save no space.
      overflow.removeAll()
    }
    guard overflow != collapsed || destination !== menu && !overflow.isEmpty else { return }
    restore()
    guard !overflow.isEmpty else { return }
    collapsed = overflow
    if let menu, let base = menu.menu {
      destination = menu
      menu.menu = base.replacingChildren(base.children + overflowCommands(overflow))
    } else {
      original = more
      let next = UIDeferredMenuElement.uncached { complete in
        complete((more.map { [$0] } ?? []) + overflowCommands(overflow))
      }
      objc_setAssociatedObject(
        next, placementKey, projectedOverflow(item), .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      provider = next
      item.additionalOverflowItems = next
    }
    for button in collapsed { button.isHidden = true }
  }

  func restore() {
    if let destination, let menu = destination.menu {
      destination.menu = menu.replacingChildren(Array(menu.children.dropLast(collapsed.count)))
    }
    if let provider, owner?.additionalOverflowItems === provider {
      owner?.additionalOverflowItems = original
    }
    destination = nil
    original = nil
    provider = nil
    for button in collapsed { button.isHidden = false }
    collapsed = []
  }
}
