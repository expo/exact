import CoreImage

extension FaceTrackingModule {
  fileprivate func attach() -> FaceReader {
    let source = FaceReader(owner: self, queue: queue)
    reader = source
    return source
  }
}

@main struct Replay {
  @MainActor static func main() async throws {
    // Vision landmark bounds in pixels from five unmirrored 640 × 480 frames.
    func box(_ x: Int, _ y: Int, _ w: Int, _ h: Int) -> CGRect {
      CGRect(x: x, y: y, width: w, height: h)
    }
    func frame(_ right: CGRect, _ left: CGRect, _ lips: CGRect, _ yaw: Float = 0) -> SIMD64<Float> {
      FaceFrame(rightEye: right, leftEye: left, lips: lips, yaw: yaw).values
    }
    let recorded = [
      frame(box(318, 256, 31, 8), box(394, 258, 31, 8), box(359, 175, 28, 1)),
      frame(box(311, 239, 29, 5), box(388, 243, 29, 3), box(353, 156, 29, 1)),
      frame(box(309, 233, 31, 8), box(388, 236, 31, 8), box(351, 143, 29, 6)),
      frame(box(284, 231, 26, 8), box(349, 230, 35, 8), box(300, 139, 26, 8), -0.7854),
      frame(box(360, 227, 33, 8), box(432, 232, 26, 7), box(419, 138, 25, 5), 0.7854),
    ]
    // Pass five images in the same order to replay through Vision on a Mac.
    let images = try CommandLine.arguments.dropFirst().map { path in
      let url = URL(fileURLWithPath: path)
      let image = CIImage(contentsOf: url)!
      return try FaceFrame.detect(VNImageRequestHandler(url: url), size: image.extent.size)!
    }
    let samples = images.isEmpty ? recorded : images
    let (rest, blink, open, right, left) = (
      samples[0], samples[1], samples[2], samples[3], samples[4]
    )
    precondition(blink[8] > rest[8] + 0.6 && blink[9] > rest[9] + 0.3)
    precondition(open[24] > rest[24] + 0.3)
    precondition(right[53] < -0.3 && left[53] > 0.3)
    for sample in [rest, blink, open, right, left] {
      precondition((0..<52).allSatisfy { (0...1).contains(sample[$0]) })
      precondition(sample[51] == 0 && sample[59] == 1 && sample[63] == 1)
      precondition(abs((52..<56).reduce(Float(0)) { $0 + sample[$1] * sample[$1] } - 1) < 0.001)
    }
    let expression = FaceFrame(
      rightEye: box(0, 0, 30, 12), leftEye: box(80, 0, 30, 6), lips: .null,
      mouth: box(0, -60, 40, 20), rightBrow: box(0, 29, 30, 6), leftBrow: box(80, 10, 30, 4)
    ).values
    precondition(expression[4] > 0 && expression[0] > 0 && expression[21] > 0)
    precondition(expression[37] > 0 && expression[24] == 0)
    let module = FaceTrackingModule()
    module.context.allowed = false
    let started = try await module.startFaceTracking(context: .init(), args: .init())
    precondition(!started)
    let first = module.attach()
    for (index, sample) in samples.enumerated() {
      module.frame(first, sample, at: Double(index))
      precondition(module.latest?.time == Double(index) && module.renderer.sample == sample)
    }
    module.frame(first, nil, at: 5)
    module.frame(first, nil, at: 6)
    precondition(module.renderer.resets == 1 && module.latest == nil)
    try await module.stopFaceTracking(context: .init(), args: .init())
    let second = module.attach()
    module.frame(second, open, at: 7)
    module.frame(first, rest, at: 8)
    module.failed(first)
    precondition(module.renderer.sample == open)
    module.failed(second)
    precondition(module.renderer.resets == 2 && module.latest == nil)
    module.destroy()
  }
}
