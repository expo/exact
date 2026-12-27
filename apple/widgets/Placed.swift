// The app's half of `placedWidgets(kind=…)` (LLP 1126.000 D15).
import AppIntents
import ObjectiveC
import UIKit
import WidgetKit

func widgetFolder() -> URL? {
  Bundle.main.bundleIdentifier.flatMap {
    FileManager.default.containerURL(
      forSecurityApplicationGroupIdentifier: "group.\($0).widgets")
  }
}

/// A person places, edits and removes widgets on the Home Screen, so the app reads them when it
/// starts and each time that it comes to the front.
@available(iOS 17.0, *)
@MainActor private final class PlacedWidgets: NSObject {
  static let key = unsafeBitCast(PlacedWidgets.self, to: UnsafeRawPointer.self)
  weak var view: SessionView?

  @objc func read() {
    WidgetCenter.shared.getCurrentConfigurations { [weak self] result in
      guard case .success(let widgets) = result else { return }
      let at = (Date.now.timeIntervalSince1970 * 1000).rounded()
      let answers = placedKinds().map { kind, choices in
        // Widgets with the same choices are one placement.
        var placements: [[String: String?]] = []
        for widget in widgets where widget.kind == kind {
          guard let chosen = choices(widget) else { continue }
          let placement = Dictionary(chosen, uniquingKeysWith: { first, _ in first })
          if !placements.contains(placement) { placements.append(placement) }
        }
        let answer = PlacedAnswer(readAt: at, placements: placements)
        return (kind, (try? JSONEncoder().encode(answer)) ?? Data())
      }
      Task { @MainActor in self?.take(answers) }
    }
  }

  private func take(_ answers: [(String, Data)]) {
    for (kind, json) in answers {
      guard let view, let session = view.session else { return }
      let (kind, json) = (Array(kind.utf8), Array(json))
      if exact_session_placed_widgets(session, kind, kind.count, json, json.count) > 0 {
        view.take()
      }
    }
  }
}

private struct PlacedAnswer: Encodable {
  let readAt: Double
  let placements: [[String: String?]]
}

@MainActor func followPlacedWidgets(_ view: SessionView) {
  guard #available(iOS 17.0, *) else { return }
  let placed = PlacedWidgets()
  placed.view = view
  objc_setAssociatedObject(view, PlacedWidgets.key, placed, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  NotificationCenter.default.addObserver(
    placed, selector: #selector(PlacedWidgets.read),
    name: UIApplication.didBecomeActiveNotification, object: nil)
  placed.read()
}
