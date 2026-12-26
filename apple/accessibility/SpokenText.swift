import ObjectiveC
import UIKit

enum SpokenState {
  static let normal = SceneState.speakNormal
  static let spellOut = SceneState.spellOut
  static let literalPunctuation = SceneState.literalPunctuation
  static let hidden = SceneState.hidden
}

/// Puts the speech attributes of `speak-as` on the labels that VoiceOver reads (LLP 1172.015 E3).
@MainActor private final class SpokenText {
  static let key = unsafeBitCast(SpokenText.self, to: UnsafeRawPointer.self)
  private var elements: [UInt32: NSObject] = [:]

  func apply(_ host: SessionView, _ scene: Snapshot) {
    var next: [UInt32: NSObject] = [:]
    for id in scene.aroundSpokenText() {
      guard let element: NSObject = host.views[id] ?? host.accessObjects[id]?.1,
        element.isAccessibilityElement, let name = element.accessibilityLabel,
        let label = scene.spoken(
          name, of: id, spell: .accessibilitySpeechSpellOut,
          punctuation: .accessibilitySpeechPunctuation)
      else { continue }
      next[id] = element
      if element.accessibilityAttributedLabel != label {
        element.accessibilityAttributedLabel = label
      }
    }
    for (id, element) in elements where next[id] !== element && !next.values.contains(element) {
      Self.clear(element)
    }
    elements = next
  }

  /// Writing a name drops the attributes. So a recycled view that has its next name by now carries
  /// none, and keeps that name.
  private static func clear(_ element: NSObject) {
    guard let label = element.accessibilityAttributedLabel else { return }
    let all = NSRange(location: 0, length: label.length)
    label.enumerateAttributes(in: all) { attributes, _, stop in
      guard
        attributes[.accessibilitySpeechSpellOut] != nil
          || attributes[.accessibilitySpeechPunctuation] != nil
      else { return }
      element.accessibilityLabel = label.string
      stop.pointee = true
    }
  }
}

/// Runs after each scene that UIKit shows, and when VoiceOver has asked for the tree, which makes
/// the elements of text that has no view.
@MainActor func refreshSpokenText(_ host: SessionView) {
  guard let scene = host.snapshot else { return }
  let held = objc_getAssociatedObject(host, SpokenText.key) as? SpokenText
  let spoken = held ?? SpokenText()
  if held == nil {
    objc_setAssociatedObject(host, SpokenText.key, spoken, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
  spoken.apply(host, scene)
}
