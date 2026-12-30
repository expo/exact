import Foundation
import ObjectiveC.runtime

@MainActor private let playerKey = unsafeBitCast(SoundPlayer.self, to: UnsafeRawPointer.self)

#if os(iOS)
  @_cdecl("exact_sequence_background_audio")
  @MainActor public func sequenceBackgroundAudio() -> Bool {
    let modes = Bundle.main.object(forInfoDictionaryKey: "UIBackgroundModes") as? [String]
    return sequenceBackgroundAudio(playback: soundSession.playback, modes: modes)
  }
#endif

/// Hands the committed operations to the session's player (LLP 1096 D8).
@MainActor
func drainSounds(_ view: SessionView) {
  guard let session = view.session else { return }
  var player = objc_getAssociatedObject(view, playerKey) as? SoundPlayer
  if player == nil {
    let bundle = Bundle.main.resourceURL ?? Bundle.main.bundleURL
    let made = SoundPlayer { bundle.appendingPathComponent($0) }
    objc_setAssociatedObject(view, playerKey, made, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    // The first drain comes just before the first frame.
    DispatchQueue.main.async { made.prepare(soundFiles) }
    player = made
  }
  var operations: [SoundOperation] = []
  withUnsafeMutablePointer(to: &operations) { pointer in
    takeSounds(session, pointer) { context, record in
      guard let record = record?.pointee else { return }
      let text = String(
        decoding: UnsafeBufferPointer(start: record.text, count: record.text_len), as: UTF8.self)
      let values = SIMD3(record.gain, record.rate, record.pan)
      let operation: SoundOperation
      switch record.kind {
      case 0, 4, 8, 12:
        operation = .play(
          id: record.id, src: text, at: record.at, values: values, looped: record.kind & 4 != 0,
          ambient: record.kind & 8 != 0)
      case 1: operation = .change(id: record.id, values: values, ramp: record.ramp)
      case 2: operation = .end(id: record.id, at: record.at)
      default: return NSLog("Sound dropped: %@", text)
      }
      context?.assumingMemoryBound(to: [SoundOperation].self).pointee.append(operation)
    }
  }
  if !operations.isEmpty { player?.send(operations) }
  #if os(iOS)
    view.rearmWakeIfClock()
  #endif
}

@MainActor
func closeSounds(_ view: SessionView) {
  (objc_getAssociatedObject(view, playerKey) as? SoundPlayer)?.close()
  objc_setAssociatedObject(view, playerKey, nil, .OBJC_ASSOCIATION_ASSIGN)
}
