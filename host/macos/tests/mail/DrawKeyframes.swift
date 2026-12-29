/// The box around the pixels that match and their number, once the renderer's queue has finished.
private func ink(
  _ texture: MTLTexture, _ queue: MTLCommandQueue, _ matches: (UInt8, UInt8, UInt8) -> Bool
) -> (box: CGRect, area: Int) {
  let fence = queue.makeCommandBuffer()!
  fence.commit()
  fence.waitUntilCompleted()
  let (width, height) = (texture.width, texture.height)
  var pixels = [UInt8](repeating: 0, count: width * height * 4)
  texture.getBytes(
    &pixels, bytesPerRow: width * 4, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
  var ink = (box: CGRect.null, area: 0)
  for i in 0..<(width * height)
  where matches(pixels[i * 4 + 2], pixels[i * 4 + 1], pixels[i * 4]) {
    ink.box = ink.box.union(CGRect(x: i % width, y: i / width, width: 1, height: 1))
    ink.area += 1
  }
  return ink
}

@MainActor private func keyframeAnimations(_ source: CALayer) -> [(String, CAAnimation)] {
  (source.animationKeys() ?? []).filter { $0.hasPrefix("exact.") }.map {
    ($0, source.animation(forKey: $0)!)
  }
}

@MainActor private func drawKeyframes(
  _ source: CALayer, _ start: Double, _ times: [Double], _ device: MTLDevice, side: Int = 64,
  at position: CGPoint = CGPoint(x: 12, y: 24.5), animations: [(String, CAAnimation)]? = nil,
  _ expected: (Int, CGRect) -> Bool
) {
  let descriptor = MTLTextureDescriptor.texture2DDescriptor(
    pixelFormat: .bgra8Unorm, width: side, height: side, mipmapped: false)
  descriptor.usage = [.renderTarget, .shaderRead, .shaderWrite]
  guard let queue = device.makeCommandQueue(),
    let texture = device.makeTexture(descriptor: descriptor)
  else { fatalError("missing keyframe render target") }
  let renderer = CARenderer(mtlTexture: texture, options: [kCARendererMetalCommandQueue: queue])
  let root = CALayer()
  root.frame = CGRect(x: 0, y: 0, width: side, height: side)
  root.backgroundColor = NSColor.black.cgColor
  root.speed = 0
  let box = CALayer()
  box.bounds = source.bounds
  box.anchorPoint = source.anchorPoint
  box.transform = source.transform
  box.position = position
  box.backgroundColor = NSColor.white.cgColor
  root.addSublayer(box)
  renderer.layer = root
  renderer.bounds = root.bounds
  defer { renderer.layer = nil }
  for (key, animation) in animations ?? keyframeAnimations(source) {
    box.add(animation, forKey: key)
  }
  for (i, time) in times.enumerated() {
    root.timeOffset = start + time
    CATransaction.flush()
    renderer.beginFrame(atTime: CACurrentMediaTime(), timeStamp: nil)
    renderer.addUpdate(root.bounds)
    renderer.render()
    renderer.endFrame()
    let drawn = ink(texture, queue) { $2 > 50 }.box
    guard expected(i, drawn) else { fatalError("keyframes after \(time) seconds drew at \(drawn)") }
  }
}
