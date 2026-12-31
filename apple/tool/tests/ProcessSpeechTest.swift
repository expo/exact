import Speech

struct LocalProcessSpeech_StartProcessListeningArgs {
  let pid: Double
  let locale: String
}
struct LocalProcessSpeech_StopProcessListeningArgs {}
struct ProcessTranscript: Sendable {
  let source: String
  let pid: Double
  let text: String
  let state: String
}

extension ProcessSpeechModule {
  var task: SFSpeechRecognitionTask? { recognition }
  func changeOutput() {
    var address = outputAddress
    route!(1, &address)
  }
}

extension CheckRecording {
  @MainActor @available(macOS 14.2, *)
  static func captions() async throws {
    let mic = SpeechModule()
    _ = try await mic.startListening(context: .init(), args: .init())
    let local = mic.take!
    defer { mic.destroy() }
    for end in ["denied", "stop", "exit", "route", "final", "destroy"] {
      defer { precondition(mic.microphone.running && !local.cancelled && !local.request.ended) }
      let child = Process()
      let pipe = Pipe()
      child.standardInput = pipe
      child.executableURL = URL(fileURLWithPath: "/bin/cat")
      try child.run()
      defer { try? pipe.fileHandleForWriting.close() }
      let pid = Double(child.processIdentifier)
      let module = ProcessSpeechModule()
      let tap = TestTap()
      let format = AVAudioFormat(
        commonFormat: .pcmFormatFloat32, sampleRate: 48000,
        channels: 2, interleaved: end == "route")!
      tap.format = format.streamDescription.pointee
      module.recorder = ProcessRecorder(tap: tap)
      var events = module.processTranscript(context: .init()).makeAsyncIterator()
      _ = await events.next()
      tap.denied = end == "denied"
      do {
        _ = try await module.startProcessListening(
          context: .init(), args: .init(pid: pid, locale: "en-US"))
        precondition(!tap.denied)
      } catch ModuleCallError.declaredRefusal(let reason) {
        precondition(tap.denied && reason.contains("System Audio Recording") && tap.stops == 1)
        module.destroy()
        continue
      }
      let task = module.task!
      precondition(task.request.requiresOnDeviceRecognition)
      _ = try await module.startProcessRecording(context: .init(), args: .init(pid: pid))
      precondition(tap.starts == 1)
      let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 64)!
      buffer.frameLength = 64
      for i in 0..<64 {
        buffer.floatChannelData![0][i * buffer.stride] = 0
        buffer.floatChannelData![1][i * buffer.stride] = 0.5
      }
      tap.sink!.append(buffer.audioBufferList)
      await wait { task.request.samples.count == 64 }
      precondition(task.request.samples.allSatisfy { $0 == 0.25 })
      task.send(Words(formattedString: "meeting"), nil)
      precondition(local.request.samples.isEmpty)
      let heard = await events.next()!
      precondition(heard.pid == pid && heard.source == "process" && heard.text == "meeting")
      if end == "destroy" {
        module.destroy()
        await wait { tap.stops == 1 }
        precondition(task.cancelled)
        continue
      }
      if end == "stop" {
        await module.recorder.abandon()
        precondition(tap.stops == 0)
      } else if end == "exit" {
        try pipe.fileHandleForWriting.close()
        await wait { task.request.ended }
      } else if end == "route" {
        module.changeOutput()
        await wait { task.request.ended }
      } else {
        task.send(Words(formattedString: "meeting over", isFinal: true), nil)
        await wait { task.cancelled }
      }
      if end == "route" || end == "exit" {
        let event = await events.next()!
        precondition(event.state == (end == "route" ? "output-changed" : "process-exited"))
      }
      let stop = Task { try await module.stopProcessListening(context: .init(), args: .init()) }
      await wait { task.request.ended }
      task.send(Words(formattedString: "meeting over", isFinal: true), nil)
      let result = try await stop.value
      precondition(result.text == "meeting over" && result.source == "process")
      let expected =
        end == "exit" ? "process-exited" : end == "route" ? "output-changed" : "finished"
      precondition(result.state == expected)
      if end == "route" || end == "final" { precondition(tap.stops == 0) }
      if end != "stop" {
        let take = try await module.recorder.stop()
        defer { try? FileManager.default.removeItem(at: take.url) }
        let saved = try AVAudioFile(forReading: take.url)
        precondition(saved.length == 64 && saved.processingFormat.channelCount == 2)
      }
      precondition(tap.stops == 1)
      module.destroy()
    }
  }
}
