import SwiftUI

@main struct TitleSurfaceProbe {
  @MainActor static func main() {
    let session = UIView()
    let title = UILabel()
    title.numberOfLines = 0
    title.text = "The next train to the city leaves in ten minutes"
    session.addSubview(title)
    let surface = ExactTitleSurface(session: session)
    precondition(surface.measure(width: nil) == nil)
    var changes = 0
    let observer = surface.objectWillChange.sink { changes += 1 }
    defer { observer.cancel() }
    func publish(_ category: UIContentSizeCategory) {
      let traits = UITraitCollection(preferredContentSizeCategory: category)
      title.font = .preferredFont(forTextStyle: .body, compatibleWith: traits)
      surface.publish(title)
    }
    publish(.large)
    surface.publish(title)
    precondition(changes == 1)
    let host = UIHostingController(rootView: ExactTitleView(surface: surface))
    if #available(iOS 16.4, *) { host.safeAreaRegions = [] }
    func fit(_ width: CGFloat) -> CGSize {
      host.sizeThatFits(in: CGSize(width: width, height: .infinity))
    }
    let ideal = fit(.infinity)
    let narrow = fit(180)
    let wide = fit(320)
    print(ideal, narrow, wide)
    precondition(ideal.width > 320 && ideal.height > 0)
    precondition(narrow.width == 180 && wide.width == 320)
    precondition(narrow.height > wide.height && wide.height > ideal.height)
    precondition(surface.measure(width: nil) == ideal)
    precondition(surface.measure(width: 0) == nil && surface.measure(width: .nan) == nil)
    precondition(session.bounds.size == .zero)
    let window = UIWindow(frame: CGRect(origin: .zero, size: narrow))
    window.rootViewController = host
    window.isHidden = false
    window.layoutIfNeeded()
    host.view.layoutIfNeeded()
    precondition(session.bounds.size == narrow)
    publish(.accessibilityLarge)
    precondition(changes == 2)
    host.view.layoutIfNeeded()
    let enlarged = fit(180)
    print(enlarged)
    precondition(enlarged.height > narrow.height)
    let native = title.sizeThatFits(CGSize(width: 180, height: CGFloat.greatestFiniteMagnitude))
    precondition(native.height == enlarged.height)
    title.text = "Recycled"
    precondition(surface.measure(width: 180) == enlarged)
    surface.publish(nil)
    precondition(surface.measure(width: 180) == nil && changes == 3)
  }
}
