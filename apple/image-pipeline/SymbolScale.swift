/// The raw value of the symbol scale on both platforms, or zero for the platform's own.
func symbolScale(_ style: ExactSceneImageStyle?) -> UInt32 {
  (style?.symbol_rendering ?? 0) >> 3 & 3
}

#if canImport(UIKit)
  import UIKit

  func scaledSymbol(_ font: UIImage.SymbolConfiguration?, _ scale: UInt32)
    -> UIImage.SymbolConfiguration?
  {
    guard scale != 0, let scale = UIImage.SymbolScale(rawValue: Int(scale)) else { return font }
    let scaled = UIImage.SymbolConfiguration(scale: scale)
    return font?.applying(scaled) ?? scaled
  }
#else
  import AppKit

  func scaledSymbol(_ font: NSImage.SymbolConfiguration, _ scale: UInt32)
    -> NSImage.SymbolConfiguration
  {
    // AppKit accepts zero as a scale here and then aborts when it draws.
    guard scale != 0, let scale = NSImage.SymbolScale(rawValue: Int(scale)) else { return font }
    return font.applying(.init(scale: scale))
  }
#endif
