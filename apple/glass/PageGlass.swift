import Foundation

private let pageUsesGlass: Bool = {
  #if os(iOS) || os(macOS)
    if #available(iOS 26, macOS 26, *) {
      return Bundle.main.object(forInfoDictionaryKey: "UIDesignRequiresCompatibility") as? Bool != true
    }
  #endif
  return false
}()

@_cdecl("exact_page_glass")
public func exactPageGlass() -> Bool {
  pageUsesGlass
}
