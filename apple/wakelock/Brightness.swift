import UIKit

@MainActor func syncBrightness(_ view: SessionView) {
  BrightnessCoordinator.attached(create: true)?.windows.sync(view)
}

@MainActor func closeBrightness(_ view: SessionView) {
  BrightnessCoordinator.attached(create: false)?.windows.close(view)
}

/// A display can have more than one foreground window (LLP 1172.008.001 D5).
@MainActor private final class BrightnessCoordinator: NSObject {
  private struct Request: Equatable {
    let screen: UIScreen
    let level: CGFloat
  }

  private struct Hold {
    let prior: CGFloat
    // Once the display changes independently, leave it alone until the last request ends.
    var applied: CGFloat?
  }

  private var requests: [ObjectIdentifier: Request] = [:]
  private var holds: [UIScreen: Hold] = [:]
  private var dirty = false

  lazy var windows = WindowVisibility(
    update: { [weak self] view, visible, _ in
      let id = ObjectIdentifier(view)
      guard visible, let screen = WindowVisibility.scene(view)?.screen,
        let session = view.session, case let level = readBrightness(session), level >= 0
      else {
        self?.set(id, nil)
        return
      }
      self?.set(id, Request(screen: screen, level: CGFloat(level)))
    },
    detach: { [weak self] id in self?.set(id, nil) },
    commit: { [weak self] in self?.apply() })

  static func attached(create: Bool) -> BrightnessCoordinator? {
    let app = UIApplication.shared
    let key = unsafeBitCast(BrightnessCoordinator.self, to: UnsafeRawPointer.self)
    if let held = objc_getAssociatedObject(app, key) as? BrightnessCoordinator { return held }
    guard create else { return nil }
    let made = BrightnessCoordinator()
    objc_setAssociatedObject(app, key, made, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    NotificationCenter.default.addObserver(
      made, selector: #selector(terminate), name: UIApplication.willTerminateNotification,
      object: nil)
    NotificationCenter.default.addObserver(
      made, selector: #selector(brightnessChanged), name: UIScreen.brightnessDidChangeNotification,
      object: nil)
    return made
  }

  @objc private func brightnessChanged(_ change: Notification) {
    guard let screen = change.object as? UIScreen, let applied = holds[screen]?.applied,
      screen.brightness != applied
    else { return }
    holds[screen]?.applied = nil
  }

  private func set(_ id: ObjectIdentifier, _ value: Request?) {
    guard requests[id] != value else { return }
    requests[id] = value
    dirty = true
  }

  @objc private func terminate() {
    requests.removeAll()
    dirty = true
    apply()
  }

  private func apply() {
    guard dirty else { return }
    dirty = false
    var levels: [UIScreen: CGFloat] = [:]
    for request in requests.values {
      levels[request.screen] = max(levels[request.screen] ?? 0, request.level)
    }
    for (screen, hold) in holds where levels[screen] == nil {
      if screen.brightness == hold.applied && hold.prior != hold.applied {
        screen.brightness = hold.prior
      }
      holds[screen] = nil
    }
    for (screen, level) in levels {
      let current = screen.brightness
      var hold = holds[screen] ?? Hold(prior: current, applied: current)
      guard current == hold.applied else {
        holds[screen]?.applied = nil
        continue
      }
      if level != current {
        screen.brightness = level
        hold.applied = screen.brightness
      }
      holds[screen] = hold
    }
  }
}
