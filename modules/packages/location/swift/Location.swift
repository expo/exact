import CoreLocation
import ExactAppModules
import ExactModules

final class ExactLocationModule: ExactModule {
  private let locator = Locator()

  func getCurrentPosition(
    context call: CallContext, args: ExactLocation_GetCurrentPositionArgs
  ) async throws -> GeolocationResult {
    await locator.locate()
  }

  func geolocationPermission(
    context call: CallContext, args: ExactLocation_GeolocationPermissionArgs
  ) async throws -> GeolocationPermission {
    GeolocationPermission(state: locator.permission)
  }

  override func destroy() { locator.finish(.unavailable) }
}

/// Answers every waiting call with one Core Location request.
@MainActor
private final class Locator: NSObject, @MainActor CLLocationManagerDelegate {
  private let manager = CLLocationManager()
  private var waiting: [CheckedContinuation<GeolocationResult, Never>] = []
  private var deadline: Task<Void, Never>?

  override init() {
    super.init()
    manager.delegate = self
    manager.desiredAccuracy = kCLLocationAccuracyHundredMeters
  }

  var permission: GeolocationPermissionState {
    switch manager.authorizationStatus {
    case .notDetermined: .prompt
    case .authorizedWhenInUse, .authorizedAlways: .granted
    default: .denied
    }
  }

  func locate() async -> GeolocationResult {
    await withCheckedContinuation { reply in
      waiting.append(reply)
      if waiting.count == 1 { begin() }
    }
  }

  func finish(_ status: GeolocationStatus, _ coords: GeolocationCoordinates? = nil) {
    deadline?.cancel()
    deadline = nil
    let replies = waiting
    waiting = []
    let result = GeolocationResult(status: status, coords: coords)
    for reply in replies { reply.resume(returning: result) }
  }

  private func begin() {
    switch permission {
    case .prompt: manager.requestWhenInUseAuthorization()
    case .denied: finish(.denied)
    case .granted:
      // The person can take any time to answer the prompt, so the deadline starts here.
      deadline = Task { [weak self] in
        try? await Task.sleep(for: .seconds(15))
        if !Task.isCancelled { self?.finish(.timeout) }
      }
      manager.requestLocation()
    }
  }

  func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
    // Core Location also calls this when the delegate is set.
    if !waiting.isEmpty, deadline == nil, permission != .prompt { begin() }
  }

  func locationManager(_ manager: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
    guard let place = locations.last else { return }
    finish(
      .located,
      GeolocationCoordinates(
        latitude: place.coordinate.latitude, longitude: place.coordinate.longitude,
        accuracy: max(0, place.horizontalAccuracy)))
  }

  func locationManager(_ manager: CLLocationManager, didFailWithError error: Error) {
    finish((error as? CLError)?.code == .denied ? .denied : .unavailable)
  }
}
