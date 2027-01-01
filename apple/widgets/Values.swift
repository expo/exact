// The app's half of a widget's values (LLP 1126.000 D8).
import Foundation

@MainActor private func publishWidgetValues(
  _ session: UnsafeMutableRawPointer, to folder: URL, options: Data.WritingOptions,
  reload: (String) -> Void
) {
  var changed = Set<String>()
  for (name, kinds, names) in widgetValues {
    let names = Array(names.utf8)
    var (bytes, count) = (nil as UnsafePointer<UInt8>?, 0)
    let read = exact_session_widget_values(session, names, names.count, &bytes, &count)
    if read < 0 {
      NSLog("%@ keeps its last values. Limit the update to 256 KiB and 100 dated entries.", name)
    }
    guard read > 0, let bytes else { continue }
    let values = Data(bytes: bytes, count: count)
    if writeWidgetValues(values, name, to: folder, options: options) == true {
      changed.formUnion(kinds)
    }
  }
  // A timeline can read both the dated entries and the rows saved in this turn.
  for kind in changed { reload(kind) }
}

/// True when WidgetKit needs a reload, nil when the previous timeline must stand.
func writeWidgetValues(
  _ values: Data, _ name: String, to folder: URL, options: Data.WritingOptions,
  authorized: () -> Bool = { true }
) -> Bool? {
  let file = folder.appendingPathComponent(name)
  if values == (try? Data(contentsOf: file)) { return false }
  guard authorized() else { return nil }
  do {
    try values.write(to: file, options: options)
    return true
  } catch {
    NSLog("%@ was not saved: %@", name, String(describing: error))
    return nil
  }
}

#if os(macOS)
  import Darwin

  private typealias MacReload = @convention(c) (UnsafePointer<CChar>) -> Void

  // Keep the library loaded for the lifetime of its entry point.
  private let reloadMacWidget: MacReload? = {
    guard
      let url = Bundle.main.privateFrameworksURL?.appendingPathComponent("ExactWidgetReload.dylib"),
      let library = dlopen(url.path, RTLD_LOCAL | RTLD_NOW),
      let reload = dlsym(library, "exact_reload_widget")
    else {
      NSLog(
        "Cannot reload desktop widgets. Check that ExactWidgetReload.dylib is embedded and signed.")
      return nil
    }
    return unsafeBitCast(reload, to: MacReload.self)
  }()

  private let macWidgetFolder: URL? = {
    let folder = FileManager.default.containerURL(
      forSecurityApplicationGroupIdentifier: macWidgetGroup)
    if folder == nil {
      NSLog("Cannot save desktop widgets. Check the App Group entitlement for %@.", macWidgetGroup)
    }
    return folder
  }()

  // Desktop widgets remain visible while the app is in front.
  @MainActor func saveWidgetValues(_ session: UnsafeMutableRawPointer) {
    guard let folder = macWidgetFolder else { return }
    publishWidgetValues(session, to: folder, options: .atomic) { kind in
      reloadMacWidget?(kind)
    }
  }
#else
  import ObjectiveC
  import UIKit
  import WidgetKit

  func widgetFolder() -> URL? {
    Bundle.main.bundleIdentifier.flatMap {
      FileManager.default.containerURL(
        forSecurityApplicationGroupIdentifier: "group.\($0).widgets")
    }
  }

  /// Saves the values that `refresh` and `rows` name. The Home Screen is behind the app, so they
  /// wait until the app leaves the front. Of several windows, the one with the latest turn saves.
  @MainActor private final class WidgetValues: NSObject {
    static let key = unsafeBitCast(WidgetValues.self, to: UnsafeRawPointer.self)
    weak var host: SessionView?

    override init() {
      super.init()
      let center = NotificationCenter.default
      for name in [
        UIApplication.willResignActiveNotification, UIApplication.didEnterBackgroundNotification,
      ] {
        center.addObserver(self, selector: #selector(save), name: name, object: nil)
      }
    }

    @objc func save() {
      guard let session = host?.session, let folder = widgetFolder() else { return }
      // The Lock Screen shows a widget while the phone is locked.
      publishWidgetValues(
        session, to: folder,
        options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication]
      ) { WidgetCenter.shared.reloadTimelines(ofKind: $0) }
    }
  }

  /// Runs after each turn. A turn behind the Home Screen saves at once.
  @MainActor func saveWidgetValues(_ host: SessionView) {
    saveWidgetValues(host, immediately: UIApplication.shared.applicationState == .background)
  }

  @MainActor func saveWidgetValues(_ host: SessionView, immediately: Bool) {
    let app = UIApplication.shared
    let held = objc_getAssociatedObject(app, WidgetValues.key) as? WidgetValues
    let values = held ?? WidgetValues()
    values.host = host
    if held == nil {
      objc_setAssociatedObject(app, WidgetValues.key, values, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
    if immediately { values.save() }
  }
#endif
