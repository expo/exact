import UIKit

/// Inspect the field at the point the host hands the option to UIKit.
@MainActor func observeCombo(_ field: UITextField, _ option: String?) -> String? {
  guard let index = CommandLine.arguments.firstIndex(of: "--observe-status") else { return option }
  let token = CommandLine.arguments[index + 1]
  if #available(iOS 18, *) {
    let expanded = field.accessibilityLabel?.contains("result") == true
    if field.accessibilityExpandedStatus != (expanded ? .expanded : .collapsed) {
      NSLog("Exact status %@ post wrong expansion", token)
    }
  }
  if let option {
    NSLog("Exact status %@ post %@", token, field.isFirstResponder ? option : "lost focus")
  }
  return option
}
