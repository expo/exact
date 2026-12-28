import CoreText
import UIKit

/// Capture the calendar glyph and the title insets in the same generation as sized buttons.
/// Only Foundation formats the live value on the worker.
final class DateMetrics {
  private struct Face {
    let font: CTFont
    let extra: CGSize
    let baseline: CGFloat
  }

  private let buttons: CaptionSnapshot
  private let empty: CGSize
  private let faces: [String: Face]
  private let scale: CGFloat
  private let locale: Locale

  @MainActor
  init?(
    faces requested: [ButtonFace: [String]], traits: UITraitCollection, symbols: [String: UIImage]
  ) {
    guard let buttons = CaptionSnapshot(faces: requested, traits: traits, symbols: symbols) else {
      return nil
    }
    self.buttons = buttons
    let locale = Locale.current
    self.locale = locale
    scale = traits.displayScale
    var captured = [String: Face]()
    var icon = CGSize.zero
    traits.performAsCurrent {
      let button = UIButton(type: .system)
      if #available(iOS 17, *) {
        button.traitOverrides.preferredContentSizeCategory = traits.preferredContentSizeCategory
        button.traitOverrides.legibilityWeight = traits.legibilityWeight
        button.traitOverrides.displayScale = traits.displayScale
        button.updateTraitsIfNeeded()
      }
      @MainActor func fit(_ title: String?) -> CGSize {
        button.configuration = dateConfiguration(title)
        button.updateConfiguration()
        let size = button.sizeThatFits(CGSize(width: 4096, height: 4096))
        button.bounds.size = size
        button.setNeedsLayout()
        button.layoutIfNeeded()
        return size
      }
      icon = fit(nil)
      for tag in dateLanguages {
        let language = tag.isEmpty ? locale : Locale(identifier: tag)
        let sample = PickerValue(.day, text: "2000-09-28", bounds: nil, locale: language)
        let size = fit(sample.title)
        guard let label = button.titleLabel, let font = label.font else { return }
        let extra = CGSize(
          width: size.width - label.bounds.width, height: size.height - label.bounds.height)
        captured[tag] = Face(
          font: font, extra: extra,
          baseline: label.convert(CGPoint.zero, to: button).y + font.ascender)
      }
    }
    guard captured.count == dateLanguages.count else { return nil }
    faces = captured
    empty = icon
  }

  func symbolSize(_ role: UnsafeBufferPointer<UInt8>) -> CGSize? { buttons.symbolSize(role) }

  func measure(
    _ face: ButtonFace, titleBytes: UnsafeBufferPointer<UInt8>, symbol: CGSize, width: Int32
  ) -> (size: CGSize, baseline: CGFloat)? {
    guard face.style == 0 else {
      return buttons.measure(face, titleBytes: titleBytes, symbol: symbol, width: width)
    }
    let tag = String(decoding: titleBytes.prefix(Int(face.size)), as: UTF8.self)
    let value = String(decoding: titleBytes.dropFirst(Int(face.size)), as: UTF8.self)
    let day = PickerValue(
      .day, text: value, bounds: nil,
      locale: tag.isEmpty ? locale : Locale(identifier: tag))
    guard let title = day.title else { return (empty, empty.height) }
    guard let metrics = faces[tag] ?? faces[""] else { return nil }
    let text = NSAttributedString(string: title, attributes: [.font: metrics.font])
    let room = CGFloat(width) / 64 - metrics.extra.width
    let bounds = text.boundingRect(
      with: CGSize(
        width: room > 0 ? room : .greatestFiniteMagnitude, height: .greatestFiniteMagnitude),
      options: [.usesLineFragmentOrigin, .usesFontLeading], context: nil)
    func snap(_ points: CGFloat) -> CGFloat { ceil(points * scale) / scale }
    let height = max(
      CTFontGetAscent(metrics.font) + CTFontGetDescent(metrics.font),
      bounds.height - max(0, CTFontGetLeading(metrics.font)))
    return (
      CGSize(
        width: snap(bounds.width) + metrics.extra.width,
        height: snap(height) + metrics.extra.height), metrics.baseline
    )
  }
}
