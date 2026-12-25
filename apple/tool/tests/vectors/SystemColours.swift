import UIKit

@main struct SystemColours {
  static func accepts(_ bytes: [UInt8]) -> Bool {
    guard let (_, end) = try? VectorRecord.decode(Data(bytes)) else { return false }
    return end == bytes.count
  }

  @MainActor static func fills(_ view: VectorView) -> [CGColor?] {
    func shapes(_ layer: CALayer) -> [CAShapeLayer] {
      ((layer as? CAShapeLayer).map { [$0] } ?? []) + (layer.sublayers ?? []).flatMap(shapes)
    }
    return shapes(view.layer).flatMap { [$0.fillColor, $0.strokeColor] }
  }

  @MainActor static func main() throws {
    let bytes = [UInt8](try Data(contentsOf: URL(fileURLWithPath: "drawing")))
    precondition(bytes[0] & 48 == 48)
    precondition((try? VectorRecord.decodeRuntime(Data(bytes))) == nil)
    #if !VECTOR_SYSTEM_COLOURS
      precondition(!accepts(bytes))
    #else
      precondition(accepts(bytes))
      for length in 0..<bytes.count { precondition(!accepts(Array(bytes[..<length]))) }
      precondition(!accepts([bytes[0] ^ 32] + bytes[1...]))
      // Paint tag 5 comes before each of these roles.
      let canvas = bytes.indices.dropLast().first {
        bytes[$0] == 5 && systemColour(UInt32(bytes[$0 + 1])) == .systemBackground
      }!
      for role in [0, 3, 255] as [UInt8] {
        var unknown = bytes
        unknown[canvas + 1] = role
        precondition(!accepts(unknown), "role \(role)")
      }

      let (record, _) = try VectorRecord.decode(Data(bytes))
      let view = VectorView(record: record)
      view.frame = CGRect(x: 0, y: 0, width: 60, height: 20)
      var seen = Set<[CGFloat]>()
      for style in [UIUserInterfaceStyle.light, .dark, .light] {
        for contrast in [UIAccessibilityContrast.normal, .high] {
          view.traitOverrides.userInterfaceStyle = style
          view.traitOverrides.accessibilityContrast = contrast
          view.traitOverrides.userInterfaceLevel = .elevated
          view.updateTraitsIfNeeded()
          view.layoutIfNeeded()
          let traits = UITraitCollection {
            $0.userInterfaceStyle = style
            $0.accessibilityContrast = contrast
            $0.userInterfaceLevel = .base
          }
          let fills = fills(view)
          for colour in [
            UIColor.secondarySystemGroupedBackground, .secondaryLabel, .systemBackground,
          ] {
            let expected = colour.resolvedColor(with: traits).cgColor
            precondition(fills.contains(expected), "\(colour) in \(traits)")
          }
          seen.insert(fills.compactMap { $0?.components }.flatMap { $0 })
        }
      }
      precondition(seen.count == 4, "each appearance has colours of its own")
    #endif
  }
}
