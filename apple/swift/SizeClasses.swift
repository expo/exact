import UIKit

@MainActor private final class SizeClassReader {
  weak var host: SessionView?

  @available(iOS, introduced: 16, obsoleted: 17)
  private final class LegacyObserver: UIView {
    weak var reader: SizeClassReader?

    override func traitCollectionDidChange(_ previous: UITraitCollection?) {
      super.traitCollectionDidChange(previous)
      if previous?.horizontalSizeClass != traitCollection.horizontalSizeClass
        || previous?.verticalSizeClass != traitCollection.verticalSizeClass
      {
        reader?.changed()
      }
    }
  }

  private func changed() {
    if let host, sampleViewGeometry(host) { host.take() }
  }

  init(_ view: UIView) {
    if #available(iOS 17, *) {
      view.registerForTraitChanges([UITraitHorizontalSizeClass.self, UITraitVerticalSizeClass.self])
      {
        [weak self] (_: UIView, _: UITraitCollection) in self?.changed()
      }
    } else {
      let observer = LegacyObserver(frame: .zero)
      observer.isHidden = true
      observer.reader = self
      view.addSubview(observer)
    }
  }
}

@MainActor func sizeClasses(_ host: SessionView, _ node: UInt32) -> UInt16 {
  // A flattened box inherits the traits of the view that hosts its contents.
  guard let view = host.views[node] ?? host.placement(node)?.0, view.window != nil else { return 0 }
  let key = UnsafeRawPointer(Unmanaged.passUnretained(SizeClassReader.self as AnyObject).toOpaque())
  let reader: SizeClassReader
  if let current = objc_getAssociatedObject(view, key) as? SizeClassReader {
    reader = current
  } else {
    reader = SizeClassReader(view)
    objc_setAssociatedObject(view, key, reader, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
  reader.host = host
  let traits = view.traitCollection
  return UInt16(traits.horizontalSizeClass.rawValue) << 8
    | UInt16(traits.verticalSizeClass.rawValue) << 12
}
