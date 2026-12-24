// Compiled in the provider file so the probe can drive the real delegate queue.
private func movieCall(_ id: UInt64 = 1) -> CallContext {
  context(request: id, gesture: true)
}

extension ExactModuleContext {
  func cameraPermission(_ call: CallContext) async throws -> Bool {
    if call.requestId == 9 {
      return try await withSDKResult(call, facility: "camera") { _ in {} }
    }
    return call.requestId != 2
  }
}

extension MovieCapture {
  func drain() async {
    await withCheckedContinuation { done in queue.async { done.resume() } }
  }

  func interrupt() async {
    await withCheckedContinuation { done in
      queue.async { [self] in
        NotificationCenter.default.post(
          name: AVCaptureSession.wasInterruptedNotification, object: capture)
        done.resume()
      }
    }
    await drain()
  }
}

extension ExactMediaModule {
  static func probeCapture(_ checks: Checks) async throws {
    let host = ExactSDKHost()
    let provider = ExactMediaModule(context: ExactModuleContext())
    let sessions = ExactMediaAudioSessions.process
    func start(_ request: UInt64) async throws {
      let call = movieCall(request)
      host.begin(call) { true }
      host.bind(provider.context, call, grants: ["media.camera", "media.microphone"])
      defer { host.retire(request) }
      try await provider.startVideoRecording(context: call, args: .init())
    }
    for (id, grant) in [(2, "media.camera"), (3, "media.microphone")] {
      do {
        try await start(UInt64(id))
        checks.that(false, "recorded without \(grant)")
      } catch {
        checks.that(
          error as? ModuleCallError == .grantDenied(capability: grant) && !provider.busy,
          "wrong permission refusal")
      }
    }
    let pending = Task { try await start(9) }
    while provider.opening == nil { await Task.yield() }
    try? await provider.setVideoRecordingMuted(context: movieCall(), args: .init(muted: true))
    checks.that(provider.opening?.isCancelled != false, "mute left a start pending")
    let started: Void? = try? await pending.value
    checks.that(started == nil && !provider.busy, "mute during permission opened the microphone")

    let cancelled = MovieCapture()
    cancelled.cancel()
    let opened: Void? = try? await cancelled.start(orientation: .portrait)
    checks.that(opened == nil && sessions.holderCount == 0, "cancelled start opened the microphone")
    let invalid: Void? = try? await start(4)
    checks.that(
      invalid == nil && !provider.busy && sessions.holderCount == 0,
      "a missing clock left a capture active")
    try await start(5)
    await provider.movie?.drain()
    checks.that(!provider.busy && sessions.holderCount == 0, "timeout held the microphone")

    try await start(6)
    do {
      try await start(7)
      checks.that(false, "opened a second take")
    } catch {
      checks.that(error as? ModuleCallError == .busy(resource: "microphone"), "wrong busy refusal")
    }
    let take = try provider.current()
    await take.interrupt()
    checks.that(!provider.busy && sessions.holderCount == 0, "interruption held the microphone")
    do {
      try await provider.setVideoRecordingMuted(context: movieCall(), args: .init(muted: true))
      checks.that(false, "muted a discarded take")
    } catch {
      guard case ModuleCallError.custom("NotRecording", _) = error else {
        checks.that(false, "wrong refusal after interruption")
        return
      }
    }
    try await start(8)
    let next = try provider.current()
    checks.that(next !== take && sessions.holderCount == 1, "restart did not own the microphone")
    provider.destroy()
    await next.drain()
    checks.that(sessions.holderCount == 0, "destroy held the microphone")
  }
}
