import UIKit

extension FieldChecks {
  @MainActor func next() {
    guard let host else { return }
    Task { @MainActor in
      defer { finish() }
      await expect("mount") { host.window?.isKeyWindow == true && host.snapshot != nil }
      guard
        let glyph = host.views.first(where: {
          type(of: $0.value) == host.tier2TextViewType($0.key)
        })?.value
      else { return failures.append("missing shaped label") }
      glyph.selectAll(nil)
      guard glyph.accessibilityValue == "Shaped" else {
        return failures.append("select shaped label")
      }
      press("Clear")
      await expect("clear shaped label") { glyph.accessibilityValue == nil }
    }
  }
}
