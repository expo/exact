import UIKit

@MainActor func readLaunchAudit(_ view: SessionView) {
  let dir = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
  let output = dir.appendingPathComponent(
    "\(ProcessInfo.processInfo.processIdentifier)-\(view.identity)")
  let press = dir.appendingPathComponent("press")
  var previous = ""
  var picture: String?
  @MainActor func sample() {
    guard view.session != nil else { return }
    var texts = view.views.values.compactMap { ($0 as? UILabel)?.text }
    if UIDevice.current.userInterfaceIdiom == .pad { texts.append("iPad") }
    for case let image as SceneImageView in view.views.values {
      if let pixels = image.displayedImage?.cgImage {
        picture = image.symbolSource
        texts.append("pixels \(pixels.width)")
      }
    }
    if let picture, view.imageLoader.pictures.expired(picture) { texts.append("released") }
    let text = texts.sorted().joined(separator: " ")
    if text != previous {
      try! text.write(to: output, atomically: true, encoding: .utf8)
      previous = text
    }
    if view.identity == 1, let name = try? String(contentsOf: press, encoding: .utf8),
      let button = view.views.values.compactMap({ $0 as? UIButton }).first(where: {
        $0.currentTitle == name || $0.configuration?.title == name
      })
    {
      try! FileManager.default.removeItem(at: press)
      button.sendActions(for: .touchUpInside)
    }
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { sample() }
  }
  sample()
}
