import AppKit
import TipKit

final class TipSlot: NSView {
  var measured: ((CGSize) -> Void)?
  private var tip: TipNSView?

  func show(_ lesson: Lesson, browse: @escaping @MainActor @Sendable () -> Void) {
    guard tip == nil else { return }
    let child = TipNSView(lesson) { action in
      if action.id == "browse" { browse() }
    }
    tip = child
    child.translatesAutoresizingMaskIntoConstraints = false
    addSubview(child)
    NSLayoutConstraint.activate([
      child.leadingAnchor.constraint(equalTo: leadingAnchor),
      child.trailingAnchor.constraint(equalTo: trailingAnchor),
      child.topAnchor.constraint(equalTo: topAnchor),
    ])
    needsLayout = true
  }

  override func layout() {
    super.layout()
    guard let tip, bounds.width > 0 else { return }
    measured?(CGSize(width: bounds.width, height: ceil(tip.fittingSize.height)))
  }

  func clear() {
    tip?.removeFromSuperview()
    tip = nil
  }
}
