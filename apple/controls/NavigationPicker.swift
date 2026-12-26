import UIKit

/// The options of a `select` as a page above the route that holds it.
/// The router has no entry for this page, so its stack is compared without it.
final class NavigationPicker: UITableViewController {
  private let owner: ExactContentOwnerId
  private weak var select: SceneSelect?
  fileprivate private(set) weak var page: UIViewController?
  fileprivate var hidesPageBar: Bool
  private var options: [SelectOption] = []
  private var chosen: Int?
  private var placed = false

  fileprivate init(
    _ select: SceneSelect, _ node: ExactSceneNode, _ page: UIViewController, hidesPageBar: Bool
  ) {
    owner = ExactContentOwnerId(node: node.node, generation: node.generation)
    (self.select, self.page, self.hidesPageBar) = (select, page, hidesPageBar)
    super.init(style: .insetGrouped)
    navigationItem.largeTitleDisplayMode = .never
    tableView.register(UITableViewCell.self, forCellReuseIdentifier: "option")
    tableView.semanticContentAttribute = select.semanticContentAttribute
  }

  required init?(coder: NSCoder) { nil }

  /// The session, while the control that opened the list can still change.
  private var host: SessionView? {
    guard let host = select?.host, host.views[owner.node] === select,
      let node = host.snapshot?.node(owner.node), node.generation == owner.generation,
      node.flags & SceneFlag.disabled == 0
    else { return nil }
    return host
  }

  fileprivate func show(_ next: [SelectOption], _ index: Int?) {
    guard let host else { return retire() }
    title = host.snapshot?.name(owner.node)
    let sameRows = next.count == options.count
    let same = sameRows && index == chosen && zip(next, options).allSatisfy { $0 == $1 }
    (options, chosen) = (next, index)
    guard !same, isViewLoaded else { return }
    if sameRows {
      tableView.reconfigureRows(at: next.indices.map { IndexPath(row: $0, section: 0) })
    } else {
      tableView.reloadData()
    }
  }

  /// Closes the list if its control is gone once the revision or the transition has ended.
  fileprivate func retire() {
    DispatchQueue.main.async { [weak self] in
      if let self, host == nil { close() }
    }
  }

  private func close() {
    guard let nav = navigationController, nav.topViewController === self else { return }
    if let change = nav.transitionCoordinator {
      change.animate(alongsideTransition: nil) { [weak self] _ in self?.retire() }
      return
    }
    let animated = shouldAnimateTransition(true, in: nav.view)
    withAnimationsEnabled(animated) { _ = nav.popViewController(animated: animated) }
  }

  override func viewIsAppearing(_ animated: Bool) {
    super.viewIsAppearing(animated)
    guard !placed, let chosen else { return }
    placed = true
    tableView.layoutIfNeeded()
    let path = IndexPath(row: chosen, section: 0)
    if tableView.indexPathsForVisibleRows?.contains(path) != true {
      tableView.scrollToRow(at: path, at: .middle, animated: false)
    }
  }

  override func viewDidDisappear(_ animated: Bool) {
    super.viewDidDisappear(animated)
    if isMovingFromParent, let select, select.window != nil {
      UIAccessibility.post(notification: .layoutChanged, argument: select)
    }
  }

  override func tableView(_: UITableView, numberOfRowsInSection _: Int) -> Int { options.count }

  override func tableView(_ table: UITableView, cellForRowAt path: IndexPath) -> UITableViewCell {
    let cell = table.dequeueReusableCell(withIdentifier: "option", for: path)
    let option = options[path.row]
    var content = cell.defaultContentConfiguration()
    content.text = option.label
    if option.disabled { content.textProperties.color = .tertiaryLabel }
    cell.contentConfiguration = content
    cell.accessoryType = path.row == chosen ? .checkmark : .none
    cell.accessibilityLabel = option.name ?? option.label
    var traits: UIAccessibilityTraits = path.row == chosen ? [.button, .selected] : .button
    if option.disabled { traits.insert(.notEnabled) }
    cell.accessibilityTraits = traits
    return cell
  }

  override func tableView(_: UITableView, shouldHighlightRowAt path: IndexPath) -> Bool {
    !options[path.row].disabled
  }

  override func tableView(_ table: UITableView, didSelectRowAt path: IndexPath) {
    table.deselectRow(at: path, animated: true)
    // The page leaves the stack with the first choice, so a second tap finds it gone.
    guard navigationController?.topViewController === self, !options[path.row].disabled else {
      return
    }
    if path.row != chosen { host?.deliverSelectValue(owner.node, options[path.row].value) }
    close()
  }
}

/// The route page that a control is on, unless a dialog or a popover holds it.
@MainActor private func stackPage(_ host: SessionView, _ select: SceneSelect) -> UIViewController? {
  guard let page = host.hostViewController(for: select), page.navigationController != nil,
    host.controllers.values.contains(where: { $0 === page })
  else { return nil }
  return page
}

extension SceneSelect {
  // The navigation stack is known only once the page holds the button.
  override func didMoveToWindow() {
    super.didMoveToWindow()
    let id = UInt32(tag)
    guard window != nil, let host, host.views[id] === self else { return }
    if pushesChoices(host, self, id) == showsMenuAsPrimaryAction { host.syncSelectFace(id) }
  }

  override func didMoveToSuperview() {
    super.didMoveToSuperview()
    if superview == nil { retireChoices(self) }
  }

  @objc fileprivate func pushChoices() {
    let id = UInt32(tag)
    guard let host, let node = host.snapshot?.node(id), pushesChoices(host, self, id),
      let page = stackPage(host, self), let nav = page.navigationController,
      host.settledTop(nav) === page
    else { return }
    let hidden = nav.isNavigationBarHidden
    let picker = NavigationPicker(self, node, page, hidesPageBar: hidden)
    choices = picker
    host.syncSelectFace(id)
    let animated = shouldAnimateTransition(true, in: nav.view)
    withAnimationsEnabled(animated) {
      nav.pushViewController(picker, animated: animated)
      if hidden { nav.setNavigationBarHidden(false, animated: animated) }
    }
  }
}

@MainActor func pushesChoices(_ host: SessionView, _ select: SceneSelect, _ id: UInt32) -> Bool {
  let form: ExactSceneFormControl? = host.snapshot?.row(id, .formcontrol)
  return form.map { $0.flags & (1 << 9) != 0 } == true && stackPage(host, select) != nil
}

@MainActor func showChoices(
  _ select: SceneSelect, _ face: inout UIButton.Configuration, _ options: [SelectOption],
  _ chosen: Int?
) {
  face.image = UIImage(systemName: "chevron.forward")
  face.preferredSymbolConfigurationForImage = .init(textStyle: .footnote).applying(
    UIImage.SymbolConfiguration(weight: .semibold))
  face.imagePlacement = .trailing
  face.imagePadding = 8
  face.imageColorTransformer = .init { _ in .tertiaryLabel }
  // The value stands at the end of its row, like that of a link.
  if select.contentHorizontalAlignment == .leading { select.contentHorizontalAlignment = .trailing }
  select.addTarget(select, action: #selector(SceneSelect.pushChoices), for: .primaryActionTriggered)
  (select.choices as? NavigationPicker)?.show(options, chosen)
}

@MainActor func retireChoices(_ select: SceneSelect) {
  (select.choices as? NavigationPicker)?.retire()
}

@MainActor func routePage(_ page: UIViewController?) -> UIViewController? {
  (page as? NavigationPicker).map(\.page) ?? page
}

@MainActor func withChoices(_ stack: [UIViewController], on nav: UINavigationController?)
  -> [UIViewController]
{
  guard let picker = nav?.topViewController as? NavigationPicker, picker.page === stack.last else {
    return stack
  }
  return stack + [picker]
}

@MainActor func hidesBar(_ nav: UINavigationController, _ hidden: Bool) -> Bool {
  guard let picker = nav.topViewController as? NavigationPicker else { return hidden }
  picker.hidesPageBar = hidden
  return false
}

/// Puts back the bar of the page below, and the list's own when the swipe is cancelled.
@MainActor func leaveChoices(
  _ host: SessionView, _ nav: UINavigationController, _ page: UIViewController,
  _ entries: [ExactSceneEntry]
) {
  guard let change = nav.transitionCoordinator,
    let picker = change.viewController(forKey: .from) as? NavigationPicker
  else { return }
  if page === picker.page, picker.hidesPageBar {
    nav.setNavigationBarHidden(true, animated: change.isAnimated)
  }
  let guarded = page !== picker.page && entries.last?.backGuarded == true
  change.animate(alongsideTransition: nil) { [weak host, weak nav, weak picker] context in
    // The context is valid only during this callback.
    let cancelled = context.isCancelled
    // UIKit finishes restoring its bar after the completion callbacks return.
    DispatchQueue.main.async {
      if cancelled, let nav, let picker, nav.topViewController === picker {
        nav.setNavigationBarHidden(false, animated: false)
        nav.setToolbarHidden(true, animated: false)
      } else if guarded {
        host?.reconcileEntriesWithoutAnimation()
      }
    }
  }
}
