#if os(iOS)
  import UIKit
  let parent = UIView(frame: CGRect(x: 0, y: 0, width: 250, height: 130))
  let box = UIView(frame: CGRect(x: 20, y: 20, width: 200, height: 80))
  parent.addSubview(box)
  let root = parent.layer
  let layer = box.layer
  @MainActor func hit(_ p: CGPoint) -> Bool {
    boxPoint(box, p, parent).map { box.bounds.contains($0) } ?? false
  }
#else
  import AppKit
  extension ExactSceneTransform { var planarAngle: CGFloat { 0 } }
  let parent = NSView(frame: CGRect(x: 0, y: 0, width: 250, height: 130))
  let box = NSView(frame: CGRect(x: 20, y: 20, width: 200, height: 80))
  parent.layer = CALayer()
  parent.wantsLayer = true
  box.layer = CALayer()
  box.wantsLayer = true
  parent.addSubview(box)
  let root = parent.layer!
  let layer = box.layer!
  root.bounds = parent.bounds
  layer.bounds = box.bounds
  if layer.superlayer == nil { root.addSublayer(layer) }
  layer.anchorPoint = .zero
  layer.position = box.frame.origin
  @MainActor func hit(_ p: CGPoint) -> Bool {
    listHit(box, box.convert(p, from: parent)).map { box.bounds.contains($0) } ?? false
  }
#endif
CATransaction.begin()
CATransaction.setDisableActions(true)
layer.backgroundColor = CGColor(gray: 1, alpha: 1)
var row = ExactSceneTransform()
row.has_list = 1
row.scale = 1
row.scale_y = 1
row.pivot_y = -40
for (degrees, scale, shift) in [(-3.0, 1.06, -4.444), (-0.5, 1.03, -0.719), (0, 0, 0)] {
  row.matrix = (1, 0, Float(tan(degrees * .pi / 180) * scale), Float(scale), 0, 0)
  #if os(iOS)
    layer.transform = boxListMatrix(row, CATransform3DIdentity)
  #else
    precondition(placeList(box, row, box.bounds.size))
  #endif
  if degrees == -0.5 {
    // The held clock is 17.5% through the animation, halfway to its 35% stop.
    let sample = MotionList(
      samples: [
        [0, 1, 0, -0.05555224, 1.06, 0, 0],
        [0.175, 1, 0, -0.008988674, 1.03, 0, 0], [0.35, 1, 0, 0.03492077, 1, 0, 0],
      ], progress: 0.175)
    let centre = CGPoint(x: (0.5 - layer.anchorPoint.x) * 200, y: (0.5 - layer.anchorPoint.y) * 80)
    layer.transform = MotionList(row, centre: centre).applying(
      to: CATransform3DIdentity, replacing: sample)
  }
  if scale == 0 {
    precondition(!hit(CGPoint(x: 100, y: 20)))
    continue
  }
  let image = CGContext(
    data: nil, width: 1000, height: 520, bitsPerComponent: 8,
    bytesPerRow: 1000, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: 0)!
  image.scaleBy(x: 4, y: 4)
  root.render(in: image)
  let pixels = image.data!.assumingMemoryBound(to: UInt8.self)
  let y = 20 + 79 * scale
  let line = (519 - Int(y * 4)) * 1000
  let xs = (0..<1000).filter { pixels[line + $0] > 127 }
  precondition(!xs.isEmpty)
  precondition(abs(Double(xs.first!) / 4 - (20 + shift)) < 0.4)
  precondition(abs(Double(xs.last! + 1) / 4 - (220 + shift)) < 0.4)
  precondition(hit(CGPoint(x: 20 + shift / 2, y: y)))
  precondition(!hit(CGPoint(x: 220 + shift / 2, y: y)))
}
CATransaction.commit()
