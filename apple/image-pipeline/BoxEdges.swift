// LLP 1263.001 D2. The live children are the extension's only source of pixels.
#if os(macOS)
  import AppKit
  typealias EdgeBox = SceneBoxView
  @available(macOS 26, *)
  private typealias NativeBackground = NSBackgroundExtensionView
#else
  import UIKit
  typealias EdgeBox = UIView
  @available(iOS 26, tvOS 26, visionOS 26, *)
  private typealias NativeBackground = UIBackgroundExtensionView
#endif

@available(iOS 26, tvOS 26, visionOS 26, macOS 26, *)
private final class BoxMirror: NativeBackground {
  var edges: UInt32 = 0 {
    didSet { if edges != oldValue { bind() } }
  }
  private var bindings: [NSLayoutConstraint] = []

  private func bind() {
    NSLayoutConstraint.deactivate(bindings)
    bindings = []
    guard edges != 0, let box = superview, let contentView else { return }
    bindings = bindEdgeBands(box, edges, self, contentView)
  }

  #if os(macOS)
    override func viewDidMoveToWindow() {
      super.viewDidMoveToWindow()
      bind()
    }
  #else
    override func didMoveToWindow() {
      super.didMoveToWindow()
      bind()
    }
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
      guard let contentView else { return nil }
      let hit = sceneHit(contentView, contentView.convert(point, from: self), event)
      return hit === contentView ? nil : hit
    }
  #endif
}

#if !os(macOS)
  @MainActor func boxEdgeContent(_ box: UIView) -> UIView {
    if #available(iOS 26, tvOS 26, visionOS 26, *),
      let mirror = box.subviews.first as? BoxMirror, let content = mirror.contentView
    {
      return content
    }
    return box
  }
#endif

@MainActor func applyBoxEdges(_ box: EdgeBox, _ edges: UInt32) {
  guard #available(iOS 26, tvOS 26, visionOS 26, macOS 26, *) else { return }
  if let mirror = box.subviews.first as? BoxMirror {
    mirror.edges = edges
    if edges == 0 {
      for child in mirror.contentView?.subviews ?? [] { box.addSubview(child) }
      mirror.removeFromSuperview()
      #if os(macOS)
        box.childContainer = nil
        box.translatesAutoresizingMaskIntoConstraints = false
      #endif
    }
    return
  }
  guard edges != 0 else { return }
  let mirror = BoxMirror()
  #if os(macOS)
    let content = box.makeContent()
    mirror.setAccessibilityElement(false)
    content.setAccessibilityElement(false)
    box.translatesAutoresizingMaskIntoConstraints = true
  #else
    let content = UIView()
  #endif
  mirror.automaticallyPlacesContentView = false
  mirror.translatesAutoresizingMaskIntoConstraints = false
  content.translatesAutoresizingMaskIntoConstraints = false
  mirror.contentView = content
  mirror.edges = edges
  box.addSubview(mirror)
}
