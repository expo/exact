// Build the route table once from the loaded plan. A fitted height, unlike its
// declaration, belongs to one presentation and must follow that visit.
private final class LoadedStops {
  typealias Detent = UISheetPresentationController.Detent

  struct Stop {
    let declared: Int
    let unit: String
    let value: Double
    let id: Detent.Identifier
  }

  var routes: [UInt32: [Stop]] = [:]
  var fitted: Set<UInt32> = []

  init(_ session: UnsafeMutableRawPointer) {
    exact_session_route_stops(session, Unmanaged.passUnretained(self).toOpaque()) {
      raw, route, index, unit, value in
      guard let raw, let unit else { return }
      let table = Unmanaged<LoadedStops>.fromOpaque(raw).takeUnretainedValue()
      let name = String(cString: unit)
      let id: Detent.Identifier
      switch name {
      case "medium": id = .medium
      case "large": id = .large
      default: id = .init("exact.route.\(route).\(name).\(index)")
      }
      if name == "fit" { table.fitted.insert(route) }
      table.routes[route, default: []].append(
        Stop(declared: index, unit: name, value: value, id: id))
    }
  }

  @MainActor
  func detents(_ host: SessionView, _ route: UInt32, _ visit: UInt64) -> [Detent]? {
    routes[route]?.map { stop in
      switch stop.unit {
      case "medium": return .medium()
      case "large": return .large()
      case "fit": return fittedRouteDetent(host, visit, stop.id)
      case "pct":
        return .custom(identifier: stop.id) { max(1, $0.maximumDetentValue * CGFloat(stop.value)) }
      default:
        return .custom(identifier: stop.id) {
          min(max(1, CGFloat(stop.value)), $0.maximumDetentValue)
        }
      }
    }
  }
}

@MainActor private func loadedStops(_ view: SessionView) -> LoadedStops? {
  guard let session = view.session else { return nil }
  let key = unsafeBitCast(LoadedStops.self, to: UnsafeRawPointer.self)
  if let stops = objc_getAssociatedObject(view, key) as? LoadedStops { return stops }
  let stops = LoadedStops(session)
  objc_setAssociatedObject(view, key, stops, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  return stops
}

@MainActor func routeInitialDetent(_ view: SessionView, _ route: UInt32)
  -> UISheetPresentationController.Detent.Identifier?
{
  guard let stops = loadedStops(view)?.routes[route], stops.first?.declared != 0 else { return nil }
  return stops.first { $0.declared == 0 }?.id
}

@MainActor func requestedSheetStop(_ view: SessionView, _ root: ExactSceneEntry)
  -> UISheetPresentationController.Detent.Identifier?
{
  guard let row: ExactSceneChrome = view.snapshot?.row(root.node, .chrome),
    row.selected_detent > 0
  else { return nil }
  return loadedStops(view)?.routes[root.route]?.first {
    $0.declared == Int(row.selected_detent) - 1
  }?.id
}
