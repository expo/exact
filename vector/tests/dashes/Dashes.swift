// Draws the fixture with the host's own view, as Core Animation shows it on a screen, and compares
// each state with the browser's ink in `pixels.txt`.
import Metal
import QuartzCore

let (width, height, scale) = (240, 180, 2)

func read(_ path: String) -> Data { try! Data(contentsOf: URL(fileURLWithPath: path)) }
func lines(_ path: String) -> [Substring] {
  String(decoding: read(path), as: UTF8.self).split(separator: "\n")
}
func outline(_ value: CGFloat) -> String { read("outline\(Int(value))").base64EncodedString() }

#if targetEnvironment(macCatalyst)
  @MainActor func makeView(_ data: Data) -> VectorView {
    let view = VectorView(record: try! VectorRecord.decode(data, at: 12).0)
    view.frame = CGRect(x: 0, y: 0, width: width, height: height)
    return view
  }

  @MainActor func show(_ values: [CGFloat], in view: VectorView, _ record: VectorRecord) {
    for (index, row) in record.rows.enumerated() {
      if row.what == 3 {
        view.setPath(record.boundShapes[index]!, wire: outline(values[index]))
      } else {
        view.setMetric(index, value: values[index])
      }
    }
    view.layoutIfNeeded()
  }

  @MainActor func drawing(_ view: VectorView) -> CALayer { view.layer }
#else
  @MainActor func makeView(_ data: Data) -> SceneVectorView {
    let view = SceneVectorView(frame: CGRect(x: 0, y: 0, width: width, height: height))
    let site = data.withUnsafeBytes { $0.loadUnaligned(fromByteOffset: 4, as: UInt32.self) }
    view.configure(
      site: site, store: MacVectorStore(data: data), currentLight: 0xff, currentDark: 0xff,
      hasCurrent: true, label: ""
    ) { _, _, _ in nil }
    return view
  }

  @MainActor func show(_ values: [CGFloat], in view: SceneVectorView, _ record: VectorRecord) {
    for (index, row) in record.rows.enumerated() {
      let node = record.boundShapes[index]!
      switch row.what {
      case 3: view.setPath(node, outline(values[index]))
      case 4: view.setRadius(node, values[index])
      case 5: view.setStrokeWidth(node, values[index])
      default: view.setDashOffset(node, values[index])
      }
    }
  }

  @MainActor func drawing(_ view: SceneVectorView) -> CALayer { view.layer!.sublayers![0] }
#endif

func shapes(_ layer: CALayer) -> [CAShapeLayer] {
  (layer.sublayers ?? []).flatMap { ($0 as? CAShapeLayer).map { [$0] } ?? shapes($0) }
}

@MainActor final class Screen {
  let device = MTLCreateSystemDefaultDevice()!
  let texture: MTLTexture
  let queue: MTLCommandQueue
  let renderer: CARenderer

  init() {
    let size = MTLTextureDescriptor.texture2DDescriptor(
      pixelFormat: .bgra8Unorm, width: width * scale, height: height * scale, mipmapped: false)
    size.usage = [.renderTarget, .shaderRead]
    size.storageMode = .shared
    texture = device.makeTexture(descriptor: size)!
    queue = device.makeCommandQueue()!
    renderer = CARenderer(
      mtlTexture: texture, options: [kCARendererMetalCommandQueue: queue])
  }

  /// The blue channel of each pixel, from the top left. The page is white and the ink black.
  func ink(_ drawing: CALayer) -> [UInt8] {
    let page = CALayer()
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    page.bounds = CGRect(x: 0, y: 0, width: width, height: height)
    page.anchorPoint = .zero
    page.backgroundColor = CGColor(gray: 1, alpha: 1)
    page.transform = CATransform3DMakeScale(CGFloat(scale), CGFloat(scale), 1)
    let parent = drawing.superlayer
    page.addSublayer(drawing)
    renderer.layer = page
    renderer.bounds = CGRect(x: 0, y: 0, width: width * scale, height: height * scale)
    CATransaction.commit()
    CATransaction.flush()
    renderer.beginFrame(atTime: CACurrentMediaTime(), timeStamp: nil)
    renderer.addUpdate(renderer.bounds)
    renderer.render()
    renderer.endFrame()
    let done = queue.makeCommandBuffer()!
    done.commit()
    done.waitUntilCompleted()
    parent?.addSublayer(drawing)
    var bytes = [UInt8](repeating: 0, count: width * height * scale * scale * 4)
    texture.getBytes(
      &bytes, bytesPerRow: width * scale * 4,
      from: MTLRegionMake2D(0, 0, width * scale, height * scale), mipmapLevel: 0)
    return stride(from: 0, to: bytes.count, by: 4).map { bytes[$0] }
  }
}

struct Page {
  let offset: String
  /// The browser's ink at the centres of squares 3 pixels wide: `#`, `.`, or `-` near an edge.
  let squares: [[Character]]

  /// The squares of a part of the page whose ink differs from the browser's.
  func differences(_ ink: [UInt8], x: Range<Int> = 0..<80, y: Range<Int> = 0..<60) -> [String] {
    y.flatMap { y in
      x.compactMap { x in
        let at = ((y * 3 + 1) * scale + 1) * width * scale + (x * 3 + 1) * scale + 1
        // At offset 1 the browser leaves a dot at the end of a curve, whose length it rounds.
        let browser = offset == "1" && x < 60 ? "." : squares[y][x]
        let ours: Character = ink[at] < 32 ? "#" : ink[at] > 223 ? "." : "-"
        if browser == "-" || browser == ours { return nil }
        return "offset \(offset) at \(x),\(y): \(ours) for \(browser)"
      }
    }
  }
}

@main struct Dashes {
  @MainActor static func main() {
    let pixels = lines("pixels")
    let pages = stride(from: 0, to: pixels.count, by: 61).map { start in
      Page(
        offset: String(pixels[start].dropFirst("offset ".count)),
        squares: pixels[start + 1...start + 60].map(Array.init))
    }
    let states = lines("rows").map { $0.split(separator: " ").map { CGFloat(Double($0)!) } }
    precondition(pages.count == 4 && states.count == 5)
    let screen = Screen()
    for seed in 0...Int(CommandLine.arguments[1])! {
      let data = read(String(seed))
      let record = try! VectorRecord.decode(data, at: 12).0
      let view = makeView(data)
      show(states[0], in: view, record)
      var wrong: [String] = []
      var outlines: [CGPath] = []
      for (page, values) in zip(pages, states[1...]) {
        show(values, in: view, record)
        let layer = drawing(view)
        wrong += page.differences(screen.ink(layer)).prefix(4)
        let now = shapes(layer).map { $0.path! }
        if !outlines.isEmpty && !zip(outlines, now).allSatisfy({ $0 === $1 }) {
          wrong.append("offset \(page.offset) drew new geometry")
        }
        outlines = now
      }
      if seed == 0 {
        let data = read("large-units")
        let record = try! VectorRecord.decode(data, at: 12).0
        let view = makeView(data)
        for page in pages {
          show([CGFloat(Double(page.offset)!)], in: view, record)
          let found = page.differences(screen.ink(drawing(view)), x: 0..<20, y: 20..<40)
          wrong += found.prefix(4).map { "large units, " + $0 }
        }
      }
      print(seed, wrong.isEmpty ? "matches the browser" : wrong.joined(separator: "; "))
      precondition(wrong.isEmpty == (seed == 0), "drawing \(seed)")
    }
  }
}
