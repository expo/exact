import ExactAppModules
import UIKit

@main struct ActionLayout {
  @MainActor static func main() throws {
    var sizes = [CGSize]()
    var events = [String]()
    let instance = Actions(
      events: ExactNativeEvents(
        emit: { _, payload in events.append(payload) }, onIntrinsicSize: { sizes.append($0) }))
    let row = instance.view
    let window = UIWindow(frame: UIScreen.main.bounds)
    let root = UIViewController()
    window.rootViewController = root
    root.view.addSubview(row)
    window.makeKeyAndVisible()
    func grades(disabled: Bool) -> [FitAction] {
      [
        FitAction(
          id: "hard", titles: ["Beaucoup trop difficile", "Trop\ndifficile"], disabled: disabled,
          symbol: "minus"),
        FitAction(
          id: "easy", titles: ["Trop facile", "Trop\nfacile"], disabled: disabled, symbol: nil),
      ]
    }
    let items = grades(disabled: false)
    try instance.update(.init(items: items, spacing: 8))
    row.layoutIfNeeded()
    precondition(sizes.isEmpty)
    let buttons = row.subviews.compactMap { $0 as? UIButton }
    func check(_ width: CGFloat, _ index: Int) -> CGFloat {
      row.frame = CGRect(x: 0, y: 0, width: width, height: 100)
      row.layoutIfNeeded()
      precondition(row.accessibilityElements as? [UIButton] == buttons && buttons.count == 2)
      for (item, button) in zip(items, buttons) {
        precondition(button.configuration?.title == item.titles[index])
        precondition(button.isAccessibilityElement && button.accessibilityLabel == item.titles[0])
        precondition(button.frame.height == sizes.last?.height)
      }
      let height = ceil(buttons.map { $0.intrinsicContentSize.height }.max()!)
      precondition(sizes.last == CGSize(width: width, height: height))
      return height
    }
    let initial = check(600, 0)
    precondition(sizes.count == 1 && buttons[0].configuration?.image != nil)
    precondition(check(268, 1) > initial)
    // This simulator executable has no application to dispatch target-action.
    let action = buttons[1].actions(forTarget: row, forControlEvent: .primaryActionTriggered)!
      .first!
    buttons[0].accessibilityTraits.insert(.selected)
    let frames = buttons.map(\.frame)
    try instance.update(.init(items: grades(disabled: true), spacing: 8))
    precondition(buttons[0].accessibilityTraits.contains(.selected))
    for button in buttons {
      precondition(!button.isEnabled)
      precondition(button.accessibilityTraits.contains(.notEnabled))
      _ = row.perform(NSSelectorFromString(action), with: button)
    }
    precondition(events.isEmpty && buttons.map(\.frame) == frames)
    precondition(check(600, 0) == initial)
    precondition(check(268, 1) > initial && buttons.map(\.frame) == frames)
    try instance.update(.init(items: items, spacing: 8))
    precondition(
      buttons.allSatisfy { $0.isEnabled && !$0.accessibilityTraits.contains(.notEnabled) })
    precondition(buttons[0].accessibilityTraits.contains(.selected))
    _ = row.perform(NSSelectorFromString(action), with: buttons[1])
    precondition(events.count == 1 && events[0].contains("activated") && events[0].contains("easy"))
    precondition(check(600, 0) == initial)
    let long = FitAction(
      id: "hard", titles: ["A very long word and a lot of words to wrap here"], disabled: true,
      symbol: "minus")
    let short = FitAction(id: "easy", titles: ["Two"], disabled: false, symbol: nil)
    try instance.update(.init(items: [long, short], spacing: 8))
    row.frame.size.width = 208
    row.layoutIfNeeded()
    precondition(!buttons[0].isEnabled && buttons[1].isEnabled)
    let label = buttons[0].titleLabel!
    precondition(label.frame.height > initial && buttons[0].bounds.contains(label.frame))
    precondition(sizes.last?.height == buttons[0].bounds.height)
    row.frame.size.width = 4
    row.layoutIfNeeded()
    precondition(buttons.allSatisfy { $0.frame.minX >= 0 && $0.frame.maxX <= 4 })
    try instance.update(.init(items: items, spacing: 8))
    row.traitOverrides.preferredContentSizeCategory = .accessibilityLarge
    row.traitOverrides.displayScale = 2
    row.updateTraitsIfNeeded()
    precondition(check(600, 1) > initial)
    _ = check(1600, 0)
    let limit = ceil(buttons[0].intrinsicContentSize.width)
    _ = check(2 * limit + 8, 0)
    _ = check(2 * limit + 6, 1)
    row.semanticContentAttribute = .forceRightToLeft
    try instance.update(.init(items: items.reversed(), spacing: 8))
    row.layoutIfNeeded()
    precondition(row.accessibilityElements as? [UIButton] == buttons.reversed())
    precondition(buttons[1].frame.minX > buttons[0].frame.minX)
    try instance.update(.init(items: [], spacing: 8))
    row.layoutIfNeeded()
    precondition(sizes.last == .zero && row.accessibilityElements?.isEmpty == true)
    print("passed")
  }
}
