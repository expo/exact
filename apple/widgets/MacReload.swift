// The Mac app loads this library only when a desktop widget needs new entries.
import WidgetKit

@_cdecl("exact_reload_widget")
public func reloadWidget(_ kind: UnsafePointer<CChar>) {
  WidgetCenter.shared.reloadTimelines(ofKind: String(cString: kind))
}
