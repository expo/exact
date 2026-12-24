import MapKit

#if os(macOS)
  private typealias Paint = NSColor
#else
  private typealias Paint = UIColor
#endif

extension MapCenter {
  fileprivate var point: CLLocationCoordinate2D { .init(latitude: latitude, longitude: longitude) }
}

private struct Path: Equatable {
  let id: String
  var key: String { (fill == nil ? "line:" : "area:") + id }
  let coordinates: [MapCenter]
  let stroke: String
  let fill: String?
  let width: Double
  let z: Double

  func renderer() -> MKOverlayPathRenderer? {
    func color(_ hex: String) -> Paint? {
      guard hex.first == "#", [7, 9].contains(hex.utf8.count),
        hex.dropFirst().allSatisfy(\.isHexDigit),
        let rgba = UInt32(hex.dropFirst() + (hex.count == 7 ? "ff" : ""), radix: 16)
      else { return nil }
      func byte(_ shift: Int) -> CGFloat { CGFloat((rgba >> shift) & 255) / 255 }
      return Paint(red: byte(24), green: byte(16), blue: byte(8), alpha: byte(0))
    }
    let points = coordinates.map(\.point)
    guard let stroke = color(stroke), width > 0, width.isFinite,
      points.allSatisfy(CLLocationCoordinate2DIsValid),
      let first = coordinates.first, let second = coordinates.first(where: { $0 != first }),
      fill == nil || coordinates.contains(where: { $0 != first && $0 != second })
    else { return nil }
    let result: MKOverlayPathRenderer
    if let fill {
      guard let paint = color(fill) else { return nil }
      result = MKPolygonRenderer(polygon: MKPolygon(coordinates: points, count: points.count))
      result.fillColor = paint
    } else {
      result = MKPolylineRenderer(polyline: MKPolyline(coordinates: points, count: points.count))
    }
    (result.overlay as? MKShape)?.title = key
    result.strokeColor = stroke
    result.lineWidth = width
    return result
  }
}

extension MapMarker {
  fileprivate var caption: String {
    let text = label.trimmingCharacters(in: .whitespacesAndNewlines)
    return text.isEmpty ? id : text
  }
}

private final class Pin: MKPointAnnotation {
  let id: String
  init(_ item: MapMarker) {
    id = item.id
    super.init()
    coordinate = item.coordinate.point
    title = item.caption
  }
}

final class MapSurface: MapCamera {
  private var paths: [String: (Path, MKOverlayPathRenderer)] = [:]
  private var pins: [String: Pin] = [:]

  override func apply(_ props: MapInstance.Props) throws {
    let areas = (props.polygons ?? []).map {
      Path(
        id: $0.id, coordinates: $0.coordinates, stroke: $0.color, fill: $0.fillColor,
        width: $0.width, z: $0.zIndex)
    }
    let lines = (props.polylines ?? []).map {
      Path(
        id: $0.id, coordinates: $0.coordinates, stroke: $0.color, fill: nil,
        width: $0.width, z: $0.zIndex)
    }
    let ordered = (areas + lines).sorted { $0.z < $1.z }
    var next: [String: (Path, MKOverlayPathRenderer)] = [:]
    var markers: [String: Pin] = [:]
    for item in ordered {
      guard !item.id.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
        next[item.key] == nil
      else {
        try owner?.emitUnavailable("Use unique, nonempty overlay IDs.")
        return
      }
      if let old = paths[item.key], old.0 == item {
        next[item.key] = old
      } else if let renderer = item.renderer() {
        next[item.key] = (item, renderer)
      } else {
        try owner?.emitUnavailable("Check \(item.id) coordinates, hex colors and positive width.")
        return
      }
    }
    for item in props.markers ?? [] {
      guard !item.id.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
        markers[item.id] == nil,
        CLLocationCoordinate2DIsValid(item.coordinate.point)
      else {
        try owner?.emitUnavailable("Give each marker a unique ID and valid coordinates.")
        return
      }
      markers[item.id] = pins[item.id] ?? Pin(item)
    }

    try super.apply(props)
    let old = map.overlays
    let overlays = ordered.map { next[$0.key]!.1.overlay }
    paths = next
    for change in overlays.map(ObjectIdentifier.init).difference(
      from: old.map(ObjectIdentifier.init))
    {
      switch change {
      case .remove(let index, _, _): map.removeOverlay(old[index])
      case .insert(let index, _, _): map.insertOverlay(overlays[index], at: index)
      }
    }
    for (id, pin) in pins where markers[id] == nil { map.removeAnnotation(pin) }
    for item in props.markers ?? [] {
      let pin = markers[item.id]!
      if pins[item.id] == nil {
        map.addAnnotation(pin)
      } else {
        if pin.coordinate.latitude != item.coordinate.latitude
          || pin.coordinate.longitude != item.coordinate.longitude
        {
          pin.coordinate = item.coordinate.point
        }
        if pin.title != item.caption { pin.title = item.caption }
      }
    }
    pins = markers
  }

  @objc func mapView(_ mapView: MKMapView, rendererFor overlay: MKOverlay) -> MKOverlayRenderer {
    guard let key = (overlay as? MKShape)?.title, let path = paths[key], path.1.overlay === overlay
    else { return MKOverlayRenderer(overlay: overlay) }
    return path.1
  }

  @objc func mapView(_ mapView: MKMapView, viewFor annotation: MKAnnotation) -> MKAnnotationView? {
    guard annotation is Pin else { return nil }
    let view = MKMarkerAnnotationView(annotation: annotation, reuseIdentifier: nil)
    view.displayPriority = .required
    view.titleVisibility = .visible
    return view
  }

  @objc func mapView(_ mapView: MKMapView, didSelect view: MKAnnotationView) {
    guard let pin = view.annotation as? Pin, pins[pin.id] === pin else { return }
    mapView.deselectAnnotation(pin, animated: false)
    do { try owner?.emitMarkerpress(pin.id) } catch {
      NSLog("Cannot encode marker press: %@", String(describing: error))
    }
  }
}
