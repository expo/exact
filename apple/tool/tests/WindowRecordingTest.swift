private let failDrain = OSAllocatedUnfairLock(initialState: false)

private func drainStatus(_ status: OSStatus) -> OSStatus {
  precondition(status == noErr)
  return failDrain.withLock { $0 } ? kVTInvalidSessionErr : status
}

private let entered = AsyncStream<Void>.makeStream()
private let resume = DispatchSemaphore(value: 0)
private let finished = AsyncStream<Void>.makeStream()
private let received = OSAllocatedUnfairLock(
  initialState: (video: CMTime.invalid, audio: CMTime.invalid))
private let delivery = OSAllocatedUnfairLock<DispatchQueue?>(initialState: nil)

private func receive(_ sample: WindowEncoder.Sample) {
  let time = sample.time
  received.withLock { $0.video = time }
}

private func receiveAudio(_ sample: WindowAudio.Sample) {
  entered.continuation.yield(())
  precondition(resume.wait(timeout: .now() + 5) == .success)
  let time = sample.captureTime
  received.withLock { $0.audio = time }
}

private func finish(_ error: Error?) {
  if failDrain.withLock({ $0 }) {
    precondition((error as? WindowEncoder.Failure)?.status == kVTInvalidSessionErr)
  } else {
    precondition(error == nil)
  }
  let times = received.withLock { $0 }
  precondition(times.video == CMTime(value: 120, timescale: 60))
  precondition(times.audio == CMTime(value: 96_017, timescale: 48_000))
  dispatchPrecondition(condition: .onQueue(delivery.withLock { $0! }))
  finished.continuation.yield(())
}

extension SCStream {
  fileprivate var audioDelivery: DispatchQueue { soundQueue! }
}

@main struct Main {
  @MainActor static func main() async throws {
    guard #available(macOS 15.2, *) else { return }
    DispatchQueue.global().asyncAfter(deadline: .now() + 10) { fatalError("recording timed out") }
    let picker = SCContentSharingPicker.shared
    let module = WindowCaptureModule()
    var starts = SCStream.starts.stream.makeAsyncIterator()
    var callbacks = entered.stream.makeAsyncIterator()
    var finishes = finished.stream.makeAsyncIterator()
    for failure in [false, true] {
      failDrain.withLock { $0 = failure }
      received.withLock { $0 = (.invalid, .invalid) }
      var state = module.windowCapture(context: CallContext()).makeAsyncIterator()
      picker.observer!.contentSharingPicker(picker, didUpdateWith: .init(audio: .on), for: nil)
      let stream = await starts.next()!
      let queue = stream.audioDelivery
      delivery.withLock { $0 = queue }
      try stream.send(120, rect: CGRect(x: 0, y: 0, width: 960, height: 540))
      stream.drain()
      let packet = Task { await stream.sendAudio(96_017) }
      _ = await callbacks.next()
      module.destroy()
      let end = await state.next()
      precondition(end?.reason == "stopped")
      _ = await finishes.next()
      await packet.value
    }
  }
}
