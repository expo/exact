// LLP 1263.001 D2. Keep the fill and live children together as the safe area changes.
#if os(macOS)
  import AppKit
  typealias EdgeBox = SceneBoxView
  @available(macOS 26, *)
  private typealias NativeBackground = NSBackgroundExtensionView
#else
  import UIKit
  private func refreshGradient<T>(_: T) {}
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
    var translated = false

    override func layout() {
      if bindings.contains(where: { !$0.isActive }) { bind() }
      super.layout()
    }

    override func viewDidMoveToWindow() {
      super.viewDidMoveToWindow()
      bind()
    }
  #else
    let children = UIView()

    override func layoutSubviews() {
      if bindings.contains(where: { !$0.isActive }) { bind() }
      super.layoutSubviews()
      if let box = superview { refreshGradient(box) }
    }

    override func didMoveToWindow() {
      super.didMoveToWindow()
      bind()
    }
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
      let hit = sceneHit(children, children.convert(point, from: self), event)
      return hit === children ? nil : hit
    }
  #endif
}

// Clip the children at the padding edge. The border and gradient belong to the
// full box inside the reflection, outside that clip.
@MainActor func boxEdgeFace(_ box: EdgeView) -> EdgeView {
  if #available(macOS 26, iOS 26, tvOS 26, visionOS 26, *),
    let mirror = box.subviews.first as? BoxMirror, let face = mirror.contentView
  {
    return face
  }
  return box
}

#if !os(macOS)
  @MainActor func boxEdgeContent(_ box: UIView) -> UIView {
    if #available(iOS 26, tvOS 26, visionOS 26, *), let mirror = box.subviews.first as? BoxMirror {
      return mirror.children
    }
    return box
  }

  @MainActor func recycleBoxEdges(_ box: UIView) {
    if #available(iOS 26, tvOS 26, visionOS 26, *), let mirror = box.subviews.first as? BoxMirror {
      mirror.edges = 0
      mirror.removeFromSuperview()
    }
  }
#endif

@MainActor func applyBoxEdges(_ box: EdgeBox, _ edges: UInt32) {
  guard #available(iOS 26, tvOS 26, visionOS 26, macOS 26, *) else { return }
  if let mirror = box.subviews.first as? BoxMirror {
    mirror.edges = edges
    guard edges == 0 else { return }
    #if os(macOS)
      for child in mirror.contentView?.subviews ?? [] {
        if child === box.childContainer {
          for view in child.subviews { box.addSubview(view) }
          box.childContainer = nil
        } else {
          box.addSubview(child)
        }
      }
      box.translatesAutoresizingMaskIntoConstraints = mirror.translated
      box.invalidateLayer()
    #else
      for child in mirror.children.subviews { box.addSubview(child) }
    #endif
    mirror.removeFromSuperview()
    return
  }
  guard edges != 0 else { return }
  let mirror = BoxMirror()
  #if os(macOS)
    let face = SceneIdentifiedView(frame: box.bounds)
    let content = box.makeContent()
    content.translatesAutoresizingMaskIntoConstraints = true
    mirror.setAccessibilityElement(false)
    face.setAccessibilityElement(false)
    content.setAccessibilityElement(false)
    mirror.translated = box.translatesAutoresizingMaskIntoConstraints
    box.translatesAutoresizingMaskIntoConstraints = true
    box.invalidateLayer()
    box.layer?.masksToBounds = false
    box.layer?.mask = nil
    // A glass group already owns the child container.
    if content.superview == nil || content.superview === box { face.addSubview(content) }
    for child in box.subviews {
      if isAppBackdropSubview(child) {
        face.addSubview(child, positioned: .below, relativeTo: face.subviews.first)
      } else {
        content.addSubview(child)
      }
    }
  #else
    let face = UIView(frame: box.bounds)
    let content = mirror.children
    content.frame = box.bounds
    content.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    content.tag = box.tag
    box.backgroundColor = nil
    box.layer.masksToBounds = false
    box.layer.mask = nil
    box.layer.cornerRadius = 0
    face.addSubview(content)
    for child in box.subviews { content.addSubview(child) }
  #endif
  mirror.automaticallyPlacesContentView = false
  mirror.translatesAutoresizingMaskIntoConstraints = false
  face.translatesAutoresizingMaskIntoConstraints = false
  mirror.contentView = face
  mirror.edges = edges
  box.addSubview(mirror)
}
