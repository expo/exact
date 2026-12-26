import MapKit

#if os(macOS)
  private typealias Paint = NSColor
  private typealias Picture = NSImage
#else
  private typealias Paint = UIColor
  private typealias Picture = UIImage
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

/// An SF Symbol, or a file of the app. One pixel is one point, or a half or a third of one if the
/// name ends in `@2x` or `@3x`.
private func picture(_ name: String) -> Picture? {
  if name.hasPrefix("symbol:sf/") {
    let symbol = String(name.dropFirst("symbol:sf/".count))
    #if os(macOS)
      return NSImage(systemSymbolName: symbol, accessibilityDescription: nil)
    #else
      return UIImage(systemName: symbol)
    #endif
  }
  guard name.hasPrefix("assets/"), !name.split(separator: "/").contains(".."),
    let file = Bundle.main.resourceURL?.appendingPathComponent(name)
  else { return nil }
  #if os(macOS)
    guard let image = NSImage(contentsOf: file), let pixels = image.representations.first else {
      return nil
    }
    let stem = file.deletingPathExtension().lastPathComponent
    let scale: CGFloat = stem.hasSuffix("@3x") ? 3 : stem.hasSuffix("@2x") ? 2 : 1
    image.size = NSSize(
      width: CGFloat(pixels.pixelsWide) / scale, height: CGFloat(pixels.pixelsHigh) / scale)
    return image
  #else
    return UIImage(contentsOfFile: file.path)
  #endif
}

private final class Pin: MKPointAnnotation {
  let id: String
  var item: MapMarker
  init(_ item: MapMarker) {
    (id, self.item) = (item.id, item)
    super.init()
    coordinate = item.coordinate.point
    title = item.caption
  }
}

final class MapSurface: MapCamera {
  private var paths: [String: (Path, MKOverlayPathRenderer)] = [:]
  private var pins: [String: Pin] = [:]
  private var pictures: [String: Picture] = [:]

  override func apply(_ props: MapInstance.Props) throws {
    let areas = (props.polygons ?? []).map {
      (
        $0.zIndex,
        Path(
          id: $0.id, coordinates: $0.coordinates, stroke: $0.color, fill: $0.fillColor,
          width: $0.width)
      )
    }
    let lines = (props.polylines ?? []).map {
      (
        $0.zIndex,
        Path(
          id: $0.id, coordinates: $0.coordinates, stroke: $0.color, fill: nil,
          width: $0.width)
      )
    }
    let ordered = (areas + lines).sorted { $0.0 < $1.0 }.map(\.1)
    var next: [String: (Path, MKOverlayPathRenderer)] = [:]
    var markers: [String: Pin] = [:]
    for item in ordered {
      guard !item.id.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
        next[item.key] == nil
      else {
        return try reject("id", "Use unique, nonempty overlay IDs.")
      }
      if let old = paths[item.key], old.0 == item {
        next[item.key] = old
      } else if let renderer = item.renderer() {
        next[item.key] = (item, renderer)
      } else {
        return try reject(item.id, "Check \(item.id) coordinates, hex colors and positive width.")
      }
    }
    for item in props.markers ?? [] {
      guard !item.id.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
        markers[item.id] == nil,
        CLLocationCoordinate2DIsValid(item.coordinate.point)
      else {
        return try reject("markers", "Give each marker a unique ID and valid coordinates.")
      }
      if let name = item.image, pictures[name] == nil {
        guard let image = picture(name) else {
          return try reject("markers", "Add \(name) to the app, or name an SF Symbol.")
        }
        pictures[name] = image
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
        let old = pin.item
        pin.item = item
        if (old.image == nil) != (item.image == nil) {
          // A pin and a picture are views of different classes.
          map.removeAnnotation(pin)
          map.addAnnotation(pin)
        } else if old != item, let view = map.view(for: pin) {
          show(item, in: view)
        }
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
    guard let pin = annotation as? Pin else { return nil }
    let kind = pin.item.image == nil ? "pin" : "picture"
    let old = mapView.dequeueReusableAnnotationView(withIdentifier: kind)
    let make = pin.item.image == nil ? MKMarkerAnnotationView.self : MKAnnotationView.self
    let view = old ?? make.init(annotation: pin, reuseIdentifier: kind)
    view.annotation = pin
    view.displayPriority = .required
    (view as? MKMarkerAnnotationView)?.titleVisibility = .visible
    show(pin.item, in: view)
    return view
  }

  private func show(_ item: MapMarker, in view: MKAnnotationView) {
    if let image = item.image.flatMap({ pictures[$0] }) {
      if view.image !== image { view.image = image }
      view.centerOffset.y = item.anchor == .bottom ? -image.size.height / 2 : 0
    }
    let name = item.title ?? item.caption
    #if os(macOS)
      view.setAccessibilityLabel(name)
    #else
      view.accessibilityLabel = name
    #endif
  }

  @objc func mapView(_ mapView: MKMapView, didSelect view: MKAnnotationView) {
    guard let pin = view.annotation as? Pin, pins[pin.id] === pin else { return }
    mapView.deselectAnnotation(pin, animated: false)
    do { try owner?.emitMarkerpress(pin.id) } catch {
      NSLog("Cannot encode marker press: %@", String(describing: error))
    }
  }
}
