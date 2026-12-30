import ExactNotifications
import Foundation

@MainActor func hearReminders(_ view: SessionView, _ module: ExactModule) {
  exactHearReminders(module) { [weak view, weak module] bytes in
    guard let view, let raw = view.session, module != nil, view.window != nil else { return }
    #if os(macOS)
      guard !view.retired else { return }
    #endif
    let accepted = bytes.withUnsafeBytes {
      exact_app_module_emit(
        raw, "@exact/notifications", "notificationshow",
        $0.bindMemory(to: UInt8.self).baseAddress, $0.count)
    }
    if accepted { view.take() }
  }
}
