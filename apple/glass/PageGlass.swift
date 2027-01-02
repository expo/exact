import Foundation

private func usesLiquidGlass(compatibility: Bool?) -> Bool {
  #if os(iOS) || os(macOS)
    if #available(iOS 26, macOS 26, *) { return compatibility != true }
  #endif
  return false
}

private let pageUsesGlass = usesLiquidGlass(
  compatibility: Bundle.main.object(forInfoDictionaryKey: "UIDesignRequiresCompatibility") as? Bool)

@_cdecl("exact_page_glass")
public func exactPageGlass() -> Bool {
  pageUsesGlass
}
