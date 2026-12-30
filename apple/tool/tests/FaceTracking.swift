import Foundation
import simd

struct CallContext {}
struct LocalFaceTracking_StartFaceTrackingArgs {}
struct LocalFaceTracking_StopFaceTrackingArgs {}
@MainActor class ExactModule {
  var context = Permission()
  func destroy() {}
}
@MainActor struct Permission {
  enum Grant { case camera }
  var allowed = true
  var beforeReply: (() async throws -> Void)?
  func request(_ grant: Grant, for call: CallContext) async throws -> Bool {
    try await beforeReply?()
    return allowed
  }
}

final class ARFaceTrackingConfiguration {
  struct Format { let framesPerSecond: Int }
  static let isSupported = true
  static let supportedVideoFormats = [Format(framesPerSecond: 30), Format(framesPerSecond: 60)]
  var videoFormat = supportedVideoFormats[0]
}
protocol ARSessionDelegate: AnyObject {
  func session(_ session: ARSession, didUpdate frame: ARFrame)
}
@MainActor final class ARSession {
  weak var delegate: ARSessionDelegate?
  var running = false
  func run(_ configuration: ARFaceTrackingConfiguration) {
    precondition(configuration.videoFormat.framesPerSecond == 60)
    running = true
  }
  func pause() { running = false }
}

struct ARFrame {
  let anchors: [Any]
  let timestamp: Double
}
struct ARFaceAnchor {
  enum BlendShapeLocation: CaseIterable {
    case browDownLeft, browDownRight, browInnerUp, browOuterUpLeft
    case browOuterUpRight, cheekPuff, cheekSquintLeft, cheekSquintRight
    case eyeBlinkLeft, eyeBlinkRight, eyeLookDownLeft, eyeLookDownRight
    case eyeLookInLeft, eyeLookInRight, eyeLookOutLeft, eyeLookOutRight
    case eyeLookUpLeft, eyeLookUpRight, eyeSquintLeft, eyeSquintRight
    case eyeWideLeft, eyeWideRight, jawForward, jawLeft
    case jawOpen, jawRight, mouthClose, mouthDimpleLeft
    case mouthDimpleRight, mouthFrownLeft, mouthFrownRight, mouthFunnel
    case mouthLeft, mouthLowerDownLeft, mouthLowerDownRight, mouthPressLeft
    case mouthPressRight, mouthPucker, mouthRight, mouthRollLower
    case mouthRollUpper, mouthShrugLower, mouthShrugUpper, mouthSmileLeft
    case mouthSmileRight, mouthStretchLeft, mouthStretchRight, mouthUpperUpLeft
    case mouthUpperUpRight, noseSneerLeft, noseSneerRight, tongueOut
  }
  var isTracked = true
  var blendShapes: [BlendShapeLocation: NSNumber] = [:]
  let transform = rotation(0)
  let leftEyeTransform = rotation(1)
  let rightEyeTransform = rotation(2)
  static func rotation(_ axis: Int) -> simd_float4x4 {
    var direction = SIMD3<Float>.zero
    direction[axis] = 1
    return simd_float4x4(simd_quatf(angle: .pi / 2, axis: direction))
  }
}

@main struct Test {
  @MainActor static func main() async throws {
    let module = FaceTrackingModule()
    func start() async throws -> Bool {
      try await module.startFaceTracking(context: CallContext(), args: .init())
    }
    module.context.allowed = false
    let denied = try await start()
    precondition(!denied && module.capture == nil)
    module.context.allowed = true
    module.context.beforeReply = {
      try await module.stopFaceTracking(context: CallContext(), args: .init())
    }
    let retired = try await start()
    precondition(!retired && module.capture == nil)
    module.context.beforeReply = nil
    let started = try await start()
    let first = module.capture!
    precondition(started && first.running)
    let delegate = first.delegate as! FaceReader
    var anchor = ARFaceAnchor()
    for (i, key) in ARFaceAnchor.BlendShapeLocation.allCases.enumerated() {
      anchor.blendShapes[key] = NSNumber(value: Float(i + 1) / 64)
    }
    func update(_ timestamp: Double) {
      delegate.session(first, didUpdate: ARFrame(anchors: [anchor], timestamp: timestamp))
    }
    for i in 1...60 {
      update(Double(i) / 60)
      precondition(module.latest?.time == Double(i) / 60)
    }
    let values = module.latest!.values
    precondition(MemoryLayout.size(ofValue: values) == 256)
    for i in 0..<52 { precondition(values[i] == Float(i + 1) / 64) }
    for axis in 0..<3 {
      for i in 0..<4 {
        let expected: Float = i == axis || i == 3 ? sqrt(0.5) : 0
        precondition(abs(values[52 + axis * 4 + i] - expected) < 0.00001)
      }
    }
    anchor.blendShapes = [.jawOpen: 2, .tongueOut: -1]
    update(2)
    precondition(
      module.latest!.values[24] == 1 && module.latest!.values[51] == 0
        && module.latest!.values[0] == 0)
    anchor.isTracked = false
    update(3)
    precondition(module.latest == nil)
    try await module.stopFaceTracking(context: CallContext(), args: .init())
    precondition(!first.running && first.delegate == nil)
    _ = try await start()
    let second = module.capture!
    anchor.isTracked = true
    update(4)
    precondition(module.latest == nil && second.running)
    delegate.sessionWasInterrupted(first)
    precondition(second.running)
    delegate.sessionWasInterrupted(second)
    precondition(!second.running && second.delegate == nil)
    _ = try await start()
    let third = module.capture!
    delegate.session(third, didFailWithError: CancellationError())
    precondition(!third.running && module.capture == nil)
    _ = try await start()
    let last = module.capture!
    module.destroy()
    precondition(!last.running && last.delegate == nil)
    let reopened = try await start()
    precondition(!reopened)
  }
}
