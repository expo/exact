import ExactAppModules
import MapKit

@main struct Viewport {
  @MainActor static func main() throws {
    let world = MKMapRect.world
    let width = world.size.width
    func visible(
      _ rect: MKMapRect, _ size: CGSize = CGSize(width: 512, height: 256),
      latitude: Double = 0, longitude: Double = 0
    ) -> MapRegion? {
      MapRegion.visible(
        center: CLLocationCoordinate2D(latitude: latitude, longitude: longitude),
        rect: rect, size: size)
    }

    let full = visible(world)!
    precondition(full.bounds.west == -180 && full.bounds.east == 180 && full.zoom == 0)
    let phone = visible(world, CGSize(width: 390, height: 320))!
    let map = MapInstance(events: ExactNativeEvents(emit: { _, _ in }, onIntrinsicSize: { _ in }))
    defer { map.destroy() }
    try map.update(.init(center: phone.center, zoom: phone.zoom))
    precondition(phone.zoom == 0 && phone.bounds == full.bounds)
    let close = visible(MKMapRect(x: 0, y: 0, width: 1, height: 1))!
    precondition(close.zoom == 22)
    for zoom in [-1.0, 23.0] {
      try map.update(.init(center: phone.center, zoom: zoom))
    }

    let half = MKMapRect(x: width / 2, y: 0, width: width / 2, height: width)
    let edge = visible(half)!
    precondition(edge.bounds.west == 0 && edge.bounds.east == 180)
    let crossing = visible(half.offsetBy(dx: width / 4, dy: 0))!
    precondition(crossing.bounds.west == 90 && crossing.bounds.east == -90)
    precondition(visible(world, .zero) == nil)
    precondition(visible(.null) == nil)
    precondition(visible(MKMapRect(x: 0, y: 0, width: 0, height: width)) == nil)
    precondition(visible(world, CGSize(width: CGFloat.greatestFiniteMagnitude, height: 1)) == nil)
    precondition(visible(world, latitude: .nan) == nil)
    precondition(visible(world, longitude: .infinity) == nil)
    let pole = visible(world, latitude: 90.01, longitude: -180.01)!
    precondition(pole.center.latitude == 90 && pole.center.longitude == -180)
  }
}
