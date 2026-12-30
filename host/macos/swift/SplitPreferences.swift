import AppKit

extension SessionView {
  func splitKey(_ route: UInt32) -> String? {
    guard let split = macSplits[route] else { return nil }
    let name =
      isPrimaryWindow
      ? "main" : (window?.delegate as? MacWindowRegistry)?.windowName(sessionId) ?? ""
    guard !name.isEmpty else { return nil }
    return "ExactSplit.\(split.name).\(name)"
  }
}
