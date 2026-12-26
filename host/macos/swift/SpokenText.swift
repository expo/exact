import AppKit
import ObjectiveC

/// Holds the names that VoiceOver reads as `speak-as` asks (LLP 1172.015 E3).
@MainActor struct MacSpokenText {
  private static let key = unsafeBitCast(MacSpokenText.self, to: UnsafeRawPointer.self)
  private typealias Attributes = AttributeScopes.AccessibilityAttributes
  private var elements: [UInt32: NSView] = [:]

  /// Runs after each scene that AppKit shows.
  mutating func applied(_ host: SessionView) {
    guard let scene = host.snapshot else { return }
    var next: [UInt32: NSView] = [:]
    for id in scene.aroundSpokenText() {
      guard let view = host.views[id], let name = Self.words(view),
        let text = scene.spoken(
          name, of: id, spell: .init(Attributes.SpellOutAttribute.name),
          punctuation: .init(Attributes.IncludesPunctuationAttribute.name))
      else { continue }
      next[id] = view
      objc_setAssociatedObject(view, Self.key, text, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
    let live = Set(next.values.map(ObjectIdentifier.init))
    for view in elements.values where !live.contains(ObjectIdentifier(view)) {
      objc_setAssociatedObject(view, Self.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
    elements = next
  }

  /// A text is read by its value, any other element by its name.
  fileprivate static func words(_ view: NSView) -> String? {
    view.accessibilityRole() == .staticText
      ? view.accessibilityValue() as? String : view.accessibilityLabel()
  }

  static func held(_ view: NSView) -> NSAttributedString? {
    objc_getAssociatedObject(view, key) as? NSAttributedString
  }
}

extension SceneIdentifiedView {
  /// VoiceOver reads a text in ranges.
  override func accessibilityAttributedString(for range: NSRange) -> NSAttributedString? {
    guard accessibilityRole() == .staticText, let text = MacSpokenText.held(self),
      range.location >= 0, NSMaxRange(range) <= text.length
    else { return super.accessibilityAttributedString(for: range) }
    return text.attributedSubstring(from: range)
  }

  /// The name of any other element has no ranges. AppKit's protocol has no attributed name, so
  /// this answers with the attribute that a SwiftUI view answers with.
  private static let spokenName = NSAccessibility.Attribute(rawValue: "AXAttributedDescription")

  override func accessibilityAttributeNames() -> [NSAccessibility.Attribute] {
    let names = super.accessibilityAttributeNames()
    return accessibilityRole() == .staticText || MacSpokenText.held(self) == nil
      ? names : names + [Self.spokenName]
  }

  override func accessibilityAttributeValue(_ attribute: NSAccessibility.Attribute) -> Any? {
    attribute == Self.spokenName
      ? MacSpokenText.held(self) : super.accessibilityAttributeValue(attribute)
  }
}
