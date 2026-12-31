import UIKit

extension TextAreaProbeMain {
  static func checkHintSizes(_ window: UIWindow) {
    let host = SessionView(frame: window.bounds)
    window.addSubview(host)
    defer { host.removeFromSuperview() }
    let scene = host.snapshot!
    let frame = CGRect(x: 10, y: 30, width: 240, height: 48)
    for input: TextInputView in [UITextField(frame: frame), SceneTextArea(frame: frame)] {
      let area = input as? SceneTextArea
      host.addSubview(input)
      host.views[1] = input
      input.tag = 1
      input.tintColor = .clear
      scene.nodes[1] = ExactSceneNode(node: 1, generation: 1, flags: SceneFlag.editable)
      scene.placeholders[1] = "HH"
      scene.hints[1]!.coloured = 1
      scene.hints[1]!.light = 0x1122_33FF
      scene.hints[1]!.dark = 0x1122_33FF
      for size: Float in [16, 22] {
        scene.fonts[1] = size
        scene.hints[1]!.editor_events = 0
        host.fieldFace(1)
        check(input.becomeFirstResponder(), "hint field refused focus")
        input.layoutIfNeeded()
        let caret = input.caretRect(for: input.beginningOfDocument)
        // Compare the insertion point. UIKit extends its caret above and below the line.
        let middle: CGFloat = area == nil ? 24 : (size == 16 ? 9 : 13)
        check(abs(caret.minX) <= 1 && abs(caret.midY - middle) <= 1, "caret \(caret) at \(size)")
        for hint: UInt32 in [12, 28] {
          scene.hints[1]!.editor_events = hint << 9
          host.fieldFace(1)
          for value in ["", "HH", ""] {
            input.textInputText = value
            input.layoutIfNeeded()
            let now = input.caretRect(for: input.beginningOfDocument)
            check(
              input.frame == frame && caret == now, "hint moved editor or caret \(caret) to \(now)")
            let drawn = value.isEmpty ? Int(hint) : Int(size)
            // Bottom of the capitals in a 48px field in Chromium at 1x.
            let baseline =
              area == nil ? (size == 16 ? 30 : 32) : [12: 12, 16: 15, 22: 21, 28: 27][drawn]!
            let c = CGContext(
              data: nil, width: 240, height: 48, bitsPerComponent: 8, bytesPerRow: 0,
              space: CGColorSpaceCreateDeviceRGB(),
              bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
            c.translateBy(x: 0, y: 48)
            c.scaleBy(x: 1, y: -1)
            input.layer.render(in: c)
            let pixels = c.data!.assumingMemoryBound(to: UInt8.self)
            let rows = (0..<48).filter { y in
              (0..<100).contains { x in pixels[y * c.bytesPerRow + x * 4 + 3] > 120 }
            }
            let height = [12: 9, 16: 12, 22: 16, 28: 20][drawn]!
            check(
              abs((rows.last ?? -2) + 1 - baseline) <= 1 && abs(rows.count - height) <= 1,
              "\(type(of: input)) \(size) \(hint) '\(value)' ink \(rows), expected \(height) at \(baseline)"
            )
          }
        }
        input.resignFirstResponder()
      }
      input.removeFromSuperview()
    }
  }
}
