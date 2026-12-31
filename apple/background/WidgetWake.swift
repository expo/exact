import ExactBackgroundAdapter
import Foundation
import WidgetKit

/// Only apps with a module task that returns a widget resource link this overload.
func exactFinishBackgroundReply(
  _ reply: Data, handler: String, plan: Data, authorized: () -> Bool
) -> ExactBackgroundHandlerOutcome {
  guard let kinds = widgetWakeKinds[handler] else { return exactDecodeBackgroundReply(reply) }
  guard authorized(), !reply.isEmpty, !plan.isEmpty, let folder = widgetFolder() else {
    return .retry
  }
  let name = Array(handler.utf8)
  var bytes = [UInt8](repeating: 0, count: 256 * 1024)
  let capacity = bytes.count
  let count = plan.withUnsafeBytes { p in
    reply.withUnsafeBytes { r in
      exact_widget_wake_values(
        p.bindMemory(to: UInt8.self).baseAddress, p.count, name, name.count,
        r.bindMemory(to: UInt8.self).baseAddress, r.count, &bytes, capacity)
    }
  }
  guard count >= 0 else {
    NSLog(
      "Exact: %@ must return the declared widget entries within 100 dates and 256 KiB.", handler)
    return .retry
  }
  let values = Data(bytes.prefix(count))
  for kind in kinds {
    guard
      let changed = writeWidgetValues(
        values, "\(kind).values", to: folder,
        options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication],
        authorized: authorized)
    else { return .retry }
    if changed { WidgetCenter.shared.reloadTimelines(ofKind: kind) }
  }
  return .done
}
