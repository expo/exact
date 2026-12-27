import ExactAppModules
import MapKit

@main struct PositionWindow {
  @MainActor static func main() throws {
    NSApplication.shared.finishLaunching()
    var events = [String]()
    let map = MapInstance(
      events: ExactNativeEvents(
        emit: { _, text in events.append(text) }, onIntrinsicSize: { _ in }))
    let center = MapCenter(latitude: 10, longitude: 60)
    let frame = CGRect(x: 0, y: 0, width: 360, height: 300)
    let window = NSWindow(
      contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
    window.contentView = map.view
    window.center()
    window.makeKeyAndOrderFront(nil)
    window.becomeKey()
    defer {
      window.orderOut(nil)
      window.contentView = nil
      map.destroy()
    }
    func wait(_ line: UInt = #line, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() && Date() < deadline {
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
      precondition(ready(), line: line)
    }
    for (accuracy, heading, valid) in [
      (nil as Double?, nil as Double?, true), (0, 360, true), (12, 80, true),
      (-1, nil, false), (.nan, nil, false), (.infinity, nil, false),
      (nil, 361, false), (nil, -.infinity, false),
    ] {
      let user = MapUser(center: center, accuracy: accuracy, heading: heading)
      precondition((MapSurface.invalid([user]) == nil) == valid)
    }
    func locate(_ longitude: Double, _ radius: Double?, _ heading: Double?) throws {
      let user = MapUser(
        center: .init(latitude: 10, longitude: longitude), accuracy: radius, heading: heading)
      try map.update(
        .init(
          center: center, zoom: 12, cameraPaddingBottom: nil, mapType: nil,
          polylines: nil, polygons: nil, markers: nil, users: [user]))
    }
    try locate(60, 400, 90)
    map.view.layoutSubtreeIfNeeded()
    let camera = map.view.subviews.compactMap { $0 as? MKMapView }.first!
    func position() -> CGFloat? {
      window.displayIfNeeded()
      CATransaction.flush()
      guard let pin = camera.annotations.first, let dot = camera.view(for: pin),
        dot.window === window, !dot.isHidden
      else { return nil }
      return dot.convert(dot.bounds, to: camera).midX
    }
    wait { position().map { abs($0 - camera.bounds.midX) < 2 } == true }
    let dot = camera.view(for: camera.annotations[0])!
    precondition(dot.accessibilityLabel() == camera.userLocation.title && !camera.showsUserLocation)
    precondition((camera.overlays.first as? MKCircle)?.radius == 400)
    let start = position()!
    let rect = camera.visibleMapRect
    try locate(60.01, nil, nil)
    wait { position().map { $0 > start + 50 } == true }
    let after = camera.visibleMapRect
    precondition(
      camera.overlays.isEmpty && after.minX == rect.minX && after.minY == rect.minY
        && after.width == rect.width && after.height == rect.height)
    try locate(61, 100, 361)
    precondition(
      events.last!.contains("heading") && camera.annotations[0].coordinate.longitude == 60.01)
    try map.setProps(["center": #"{"latitude":10,"longitude":60}"#, "zoom": "12"])
    precondition(camera.annotations.isEmpty)
  }
}
