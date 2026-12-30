import ExactAppModules

import enum ExactModules.ModuleCallError

#if os(macOS)
  import AppKit
  private final class ActionButton: NSButton {
    override var canBecomeKeyView: Bool { isEnabled && !isHiddenOrHasHiddenAncestor }
  }
#else
  import UIKit
  private typealias ActionButton = UIButton
#endif

final class FitActionsModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [Actions.tag: Actions.factory { _, events in Actions(events: events) }]
  }
}

final class Actions: LocalFitActions_FitActions {
  private let row = ActionRow()
  override var view: ExactNativeView { row }
  #if os(macOS)
    override var keyView: NSView? { row.buttons.first }
  #endif

  override func update(_ props: Props) throws {
    let count = props.items.first?.titles.count ?? 0
    guard Set(props.items.map(\.id)).count == props.items.count,
      props.items.allSatisfy({
        !$0.id.isEmpty && count > 0 && $0.titles.count == count
          && $0.titles.allSatisfy { !$0.isEmpty }
      })
    else {
      throw ModuleCallError.invalidArgument(
        field: "items",
        detail: "Give each action a distinct nonempty id and the same number of nonempty titles.")
    }
    guard props.spacing.isFinite, props.spacing >= 0 else {
      throw ModuleCallError.invalidArgument(field: "spacing", detail: "Use a nonnegative gap.")
    }
    row.report = { [weak self] in self?.events.intrinsicSize($0) }
    row.activate = { [weak self] in try? self?.emitActivated($0) }
    row.update(props.items, gap: props.spacing)
  }
}

private final class ActionRow: ExactNativeView {
  var report: ((CGSize) -> Void)?
  var activate: ((String) -> Void)?
  private var reported = CGSize.zero
  private var items: [FitAction] = []
  private(set) var buttons: [ActionButton] = []
  private var sizes: [CGSize] = []
  private var gap: CGFloat = 0
  private var selected: Int?

  func update(_ next: [FitAction], gap: CGFloat) {
    self.gap = gap
    var previous = Dictionary(uniqueKeysWithValues: zip(items.map(\.id), buttons))
    #if os(macOS)
      let successor = buttons.last?.nextKeyView
      for button in buttons { button.nextKeyView = nil }
    #endif
    items = next
    buttons = items.map { item in
      if let button = previous.removeValue(forKey: item.id) { return button }
      let button = ActionButton(frame: .zero)
      #if os(macOS)
        button.target = self
        button.action = #selector(press)
      #else
        button.addTarget(self, action: #selector(press), for: .primaryActionTriggered)
      #endif
      addSubview(button)
      return button
    }
    for button in previous.values { button.removeFromSuperview() }
    #if os(macOS)
      for (a, b) in zip(buttons, buttons.dropFirst()) { a.nextKeyView = b }
      buttons.last?.nextKeyView = successor
      let children = buttons.compactMap(\.cell)
      setAccessibilityChildren(children)
      setAccessibilityChildrenInNavigationOrder(children)
    #else
      accessibilityElements = buttons
    #endif
    sizes.removeAll()
    fit()
  }

  @objc private func press(_ sender: ActionButton) {
    if let index = buttons.firstIndex(of: sender) { activate?(items[index].id) }
  }

  private func configure(_ button: ActionButton, _ item: FitAction, _ index: Int) {
    let title = item.titles[index]
    #if os(macOS)
      button.bezelStyle = .regularSquare
      button.font = NSFont.preferredFont(forTextStyle: .body)
      button.cell?.wraps = true
      button.title = title
      button.image = item.symbol.flatMap {
        NSImage(systemSymbolName: $0, accessibilityDescription: nil)
      }
      button.imagePosition = button.image == nil ? .noImage : .imageLeading
      button.cell?.setAccessibilityLabel(item.titles[0])
    #else
      var style = UIButton.Configuration.tinted()
      style.title = title
      style.titleAlignment = .center
      style.image = item.symbol.flatMap { UIImage(systemName: $0) }
      style.imagePadding = 4
      let font = UIFont.preferredFont(forTextStyle: .body, compatibleWith: traitCollection)
      style.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer {
        attributes in
        var next = attributes
        next.font = font
        return next
      }
      button.configuration = style
      button.titleLabel?.numberOfLines = 0
      button.isAccessibilityElement = true
      button.accessibilityLabel = item.titles[0]
    #endif
  }

  private func measure() {
    // Measure each complete alternative independently of what is on screen.
    let probe = ActionButton(frame: .zero)
    #if os(iOS)
      // Let UIKit resolve the symbol and configuration in the same trait environment.
      probe.isHidden = true
      addSubview(probe)
      defer { probe.removeFromSuperview() }
    #endif
    sizes = items[0].titles.indices.map { index in
      var size = CGSize.zero
      for item in items {
        configure(probe, item, index)
        let natural = probe.intrinsicContentSize
        size.width = max(size.width, ceil(natural.width))
        size.height = max(size.height, ceil(natural.height))
      }
      return size
    }
    selected = nil
  }

  private func fit() {
    guard !items.isEmpty else {
      selected = nil
      publish(.zero)
      return
    }
    guard bounds.width > 0 else { return }
    if sizes.isEmpty { measure() }
    let step = (bounds.width + gap) / CGFloat(buttons.count)
    let width = max(0, step - gap)
    let index = sizes.firstIndex { $0.width <= width } ?? sizes.indices.last
    let height = index.map { sizes[$0].height } ?? 0
    if let index {
      #if os(macOS)
        let rtl = userInterfaceLayoutDirection == .rightToLeft
      #else
        let rtl = effectiveUserInterfaceLayoutDirection == .rightToLeft
      #endif
      for (i, button) in buttons.enumerated() {
        if selected != index { configure(button, items[i], index) }
        let x = CGFloat(rtl ? buttons.count - 1 - i : i) * step
        button.frame = CGRect(x: x, y: 0, width: width, height: height)
      }
    }
    selected = index
    // The host uses the reported aspect ratio when the row has an explicit width.
    publish(CGSize(width: bounds.width, height: height))
  }

  private func publish(_ size: CGSize) {
    if reported != size {
      reported = size
      report?(size)
    }
  }

  #if os(macOS)
    override func layout() {
      super.layout()
      fit()
    }
  #else
    override func layoutSubviews() {
      super.layoutSubviews()
      fit()
    }

    override func traitCollectionDidChange(_ previous: UITraitCollection?) {
      super.traitCollectionDidChange(previous)
      if previous?.preferredContentSizeCategory != traitCollection.preferredContentSizeCategory
        || previous?.displayScale != traitCollection.displayScale
      {
        sizes.removeAll()
        fit()
      }
    }
  #endif
}
