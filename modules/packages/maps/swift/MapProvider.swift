import ExactAppModules
import MapKit

import enum ExactModules.ModuleCallError

private func clampedZoom(_ zoom: Double) -> Double {
  min(22, max(0, zoom))
}

final class ExactMapsModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [MapInstance.tag: MapInstance.factory { _, events in MapInstance(events: events) }]
  }
}

final class MapInstance: ExactMaps_Map {
  private let surface = MapSurface(frame: .zero)

  override var view: ExactNativeView { surface }

  override func update(_ props: Props) throws {
    let center = props.center
    guard (-90...90).contains(center.latitude), (-180...180).contains(center.longitude) else {
      return try surface.reject("center", "Use degrees within latitude ±90 and longitude ±180.")
    }
    guard props.zoom.isFinite else {
      return try surface.reject("zoom", "Use a finite zoom.")
    }
    surface.owner = self
    try surface.apply(props)
  }

  override func destroy() {
    surface.owner = nil
    surface.map.delegate = nil
  }
}

class MapCamera: ExactNativeView, MKMapViewDelegate {
  weak var owner: MapInstance?
  let map = MKMapView(frame: .zero)
  private var requested: (MapCenter, Double)?
  private var last: MapRegion?
  private var echoes: [(region: MapRegion, at: TimeInterval)] = []
  private var pending = false
  private var applying = false

  func reject(_ field: String, _ detail: String) throws {
    guard requested != nil else {
      throw ModuleCallError.invalidArgument(field: field, detail: detail)
    }
    try owner?.emitUnavailable(detail)
  }

  func apply(_ props: MapInstance.Props) throws {
    request(props.center, zoom: clampedZoom(props.zoom))
  }

  private func request(_ center: MapCenter, zoom: Double) {
    if requested?.0 == center && requested?.1 == zoom { return }
    requested = (center, zoom)
    // Only an unanswered gesture can come back after a newer pan.
    let now = ProcessInfo.processInfo.systemUptime
    if let echo = echoes.firstIndex(where: {
      now - $0.at < 1 && $0.region.center == center && $0.region.zoom == zoom
    }) {
      echoes.removeFirst(echo + 1)
      return
    }
    echoes.removeAll()
    pending = true
    if map.delegate == nil { map.delegate = self }
    placeMap()
  }

  #if os(macOS)
    override func layout() {
      super.layout()
      placeMap()
    }
  #else
    override func layoutSubviews() {
      super.layoutSubviews()
      placeMap()
    }
  #endif

  private func placeMap() {
    guard owner != nil, let (center, zoom) = requested, !bounds.isEmpty else { return }
    if map.superview == nil {
      map.isPitchEnabled = false
      map.isRotateEnabled = false
      addSubview(map)
    }
    if map.frame != bounds { map.frame = bounds }
    guard pending else { return }
    pending = false
    if last?.center == center && last?.zoom == zoom { return }

    // MapLibre zoom zero spans the world in 512 logical points.
    let scale = MKMapRect.world.size.width / (512 * exp2(zoom))
    let width = bounds.width * scale
    let height = bounds.height * scale
    let point = MKMapPoint(
      CLLocationCoordinate2D(latitude: center.latitude, longitude: center.longitude))
    let rect = MKMapRect(
      x: point.x - width / 2, y: point.y - height / 2, width: width, height: height)
    applying = true
    defer { applying = false }
    map.setVisibleMapRect(rect, animated: false)
  }

  func mapView(_ mapView: MKMapView, regionDidChangeAnimated animated: Bool) {
    guard let owner, !pending,
      let region = MapRegion.visible(
        center: map.centerCoordinate, rect: map.visibleMapRect, size: map.bounds.size),
      region != last
    else { return }
    do {
      try owner.emitOnregionchange(region)
      if !applying && (requested?.0 != region.center || requested?.1 != region.zoom) {
        let now = ProcessInfo.processInfo.systemUptime
        echoes.removeAll { now - $0.at >= 1 }
        echoes.append((region, now))
      }
      last = region
    } catch {
      NSLog("Cannot encode map region: %@", String(describing: error))
    }
  }
}

extension MapRegion {
  static func visible(center: CLLocationCoordinate2D, rect: MKMapRect, size: CGSize) -> MapRegion? {
    guard size.width > 0, size.height > 0, !rect.isEmpty,
      rect.minX.isFinite, rect.maxX.isFinite, rect.minY.isFinite, rect.maxY.isFinite,
      center.latitude.isFinite, center.longitude.isFinite
    else { return nil }
    let world = MKMapRect.world.size.width
    let zoom = log2(world * size.width / (512 * rect.size.width))
    guard zoom.isFinite else { return nil }
    func latitude(_ y: Double) -> Double {
      MKMapPoint(x: 0, y: min(world, max(0, y))).coordinate.latitude
    }
    func longitude(_ x: Double) -> Double {
      let fraction = x / world
      return (fraction - floor(fraction)) * 360 - 180
    }
    let full = rect.size.width >= world
    let east = longitude(rect.maxX)
    return MapRegion(
      center: MapCenter(
        latitude: min(90, max(-90, center.latitude)),
        longitude: min(180, max(-180, center.longitude))),
      zoom: clampedZoom(zoom),
      bounds: MapBounds(
        north: latitude(rect.minY), south: latitude(rect.maxY),
        east: full || east == -180 ? 180 : east,
        west: full ? -180 : longitude(rect.minX))
    )
  }
}
