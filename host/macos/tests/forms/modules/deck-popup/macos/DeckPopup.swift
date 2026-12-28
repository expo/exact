import AppKit
import ExactAppModules

final class DeckPopupModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [DeckPopup.tag: DeckPopup.factory { _, events in DeckPopup(events: events) }]
  }
}

private final class DeckButton: NSPopUpButton {
  override func accessibilityValue() -> Any? { selectedItem?.title }
}

private final class Face: NSTextField {
  override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

final class DeckPopup: LocalDeckPopup_DeckPopup {
  private let button = DeckButton(frame: .zero, pullsDown: false)
  let face: NSTextField = Face(labelWithString: "")
  private var choices: [Choice] = []
  private var committed: Int?
  override var view: NSView { button }

  override init(events: ExactNativeEvents) {
    super.init(events: events)
    (button.cell as! NSPopUpButtonCell).usesItemFromMenu = false
    button.autoenablesItems = false
    button.target = self
    button.action = #selector(pick)
    face.setAccessibilityElement(false)
    face.lineBreakMode = .byTruncatingTail
    face.translatesAutoresizingMaskIntoConstraints = false
    button.addSubview(face)
    NSLayoutConstraint.activate([
      face.leadingAnchor.constraint(equalTo: button.leadingAnchor, constant: 10),
      face.trailingAnchor.constraint(equalTo: button.trailingAnchor, constant: -26),
      face.centerYAnchor.constraint(equalTo: button.centerYAnchor),
    ])
  }

  override func update(_ props: Props) {
    button.setAccessibilityLabel(props.label)
    choices = props.choices
    button.removeAllItems()
    for choice in choices {
      let item = NSMenuItem(title: choice.title, action: nil, keyEquivalent: "")
      item.isEnabled = !choice.disabled
      button.menu?.addItem(item)
    }
    committed = choices.firstIndex { $0.value == props.selection }
    face.stringValue = committed.map { choices[$0].short } ?? ""
    restore()
  }

  private func restore() {
    button.selectItem(at: committed ?? -1)
  }

  @objc private func pick() {
    let index = button.indexOfSelectedItem
    // A declined pick may leave the props unchanged, with no update to restore the checkmark.
    restore()
    guard choices.indices.contains(index), index != committed, !choices[index].disabled else {
      return
    }
    try? emitPicked(choices[index].value)
  }

  override func destroy() {
    button.target = nil
    button.action = nil
  }
}
