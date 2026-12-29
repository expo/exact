import UIKit

/// A pop-up keeps its title on one line. UIKit can give two titles in the same
/// font different insets, so keep the fit of each title that the plan names.
final class FormMetrics {
  private typealias Fit = (size: CGSize, baseline: CGFloat)
  private let buttons: FormBase
  private let fits: [UInt32: [ButtonByteKey: Fit]]

  @MainActor
  init?(faces: [ButtonFace: [String]], traits: UITraitCollection, symbols: [String: UIImage]) {
    let traits = textSizeTraits(traits)
    guard let buttons = FormBase(faces: faces, traits: traits, symbols: symbols) else { return nil }
    self.buttons = buttons
    var captured = [UInt32: [ButtonByteKey: Fit]]()
    traits.performAsCurrent {
      let button = UIButton(type: .system)
      applyButtonTraits(button, traits)
      captureFormButtons { key, rtl, title, face in
        button.semanticContentAttribute = rtl ? .forceRightToLeft : .forceLeftToRight
        button.configuration = face
        button.updateConfiguration()
        // Outside a window the indicator and image keep the system's text size.
        for child in button.subviews { applyButtonTraits(child, traits) }
        let size = button.sizeThatFits(CGSize(width: 4096, height: 4096))
        button.bounds.size = size
        button.setNeedsLayout()
        button.layoutIfNeeded()
        var baseline = size.height
        if !title.isEmpty, let label = button.titleLabel {
          baseline = label.convert(CGPoint.zero, to: button).y + label.font.ascender
        }
        captured[key, default: [:]][ButtonByteKey(title)] = (size, baseline)
      }
    }
    fits = captured
  }

  func symbolSize(_ role: UnsafeBufferPointer<UInt8>) -> CGSize? { buttons.symbolSize(role) }

  func measure(
    _ face: ButtonFace, titleBytes: UnsafeBufferPointer<UInt8>, symbol: CGSize, width: Int32
  ) -> (size: CGSize, baseline: CGFloat)? {
    if face.style == 0, let options = fits[face.size] {
      return options[ButtonByteKey(titleBytes)]
    }
    return buttons.measure(face, titleBytes: titleBytes, symbol: symbol, width: width)
  }
}
