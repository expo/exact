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
    window.makeKeyAndOrderFront(nil)
    defer {
      window.orderOut(nil)
      window.contentView = nil
      map.destroy()
    }
    func wait(_ line: UInt = #line, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() && Date() < deadline {
        if let event = NSApp.nextEvent(
          matching: .any, until: Date().addingTimeInterval(0.05), inMode: .default, dequeue: true)
        {
          NSApp.sendEvent(event)
        }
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
    wait { camera.annotations.count == 1 && camera.view(for: camera.annotations[0]) != nil }
    let dot = camera.view(for: camera.annotations[0])!
    precondition(dot.accessibilityLabel() == camera.userLocation.title && !camera.showsUserLocation)
    precondition((camera.overlays.first as? MKCircle)?.radius == 400)
    func x() -> CGFloat { dot.convert(dot.bounds, to: camera).midX }
    wait { abs(x() - camera.bounds.midX) < 2 }
    let start = x()
    let rect = camera.visibleMapRect
    try locate(60.01, nil, nil)
    wait { x() > start + 50 && !dot.isHidden }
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
