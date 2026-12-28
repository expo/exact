import AVFoundation

@MainActor class ExactModule {
  var context: ExactModule { self }
  func window(_ call: CallContext) throws -> NSWindow { fatalError("Unexpected save panel") }
  func destroy() {}
}
struct CallContext {}
struct LocalSystemAudio_StartProcessRecordingArgs { let pid: Double }
struct LocalSystemAudio_StopProcessRecordingArgs {}
enum ModuleCallError: Error {
  case busy(resource: String)
  case declaredRefusal(reason: String)
}

@main struct CheckRecording {
  static func main() async throws {
    guard #available(macOS 14.2, *) else { return }
    let source = ProcessRecorder.source(37)
    precondition(source.processes == [37] && !source.isExclusive && source.isPrivate)
    if #available(macOS 26, *) { precondition(!source.isProcessRestoreEnabled) }
    let module = SystemAudioModule()
    for pid in [0, -1, 1.5, Double(getpid()), Double(Int32.max)] {
      do {
        _ = try await module.startProcessRecording(context: .init(), args: .init(pid: pid))
        fatalError("Captured an invalid source")
      } catch ModuleCallError.declaredRefusal {}
    }
    do {
      _ = try await module.stopProcessRecording(context: .init(), args: .init())
      fatalError("Returned a recording after a refusal")
    } catch ModuleCallError.declaredRefusal {}
    module.destroy()

    for interleaved in [true, false] {
      let format = AVAudioFormat(
        commonFormat: .pcmFormatFloat32, sampleRate: 48000,
        channels: 2, interleaved: interleaved)!
      let input = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 64)!
      input.frameLength = 64
      for i in 0..<64 {
        input.floatChannelData![0][i * input.stride] = 0.25
        input.floatChannelData![1][i * input.stride] = -0.5
      }
      let file = try RecordingFile(format.streamDescription.pointee)
      file.append(input.audioBufferList)
      file.append(input.audioBufferList)
      let url = try file.finish()
      defer { try? FileManager.default.removeItem(at: url) }
      let saved = try AVAudioFile(forReading: url)
      precondition(saved.length == 128 && saved.processingFormat.sampleRate == 48000)
      let samples = AVAudioPCMBuffer(pcmFormat: saved.processingFormat, frameCapacity: 128)!
      try saved.read(into: samples)
      for i in 0..<128 {
        precondition(samples.floatChannelData![0][i] == 0.25)
        precondition(samples.floatChannelData![1][i] == -0.5)
      }
      let abandoned: URL
      do {
        let empty = try RecordingFile(format.streamDescription.pointee)
        abandoned = empty.url
        do {
          _ = try empty.finish()
          fatalError("Published an empty recording")
        } catch ModuleCallError.declaredRefusal {}
      }
      precondition(!FileManager.default.fileExists(atPath: abandoned.path))
    }
  }
}
