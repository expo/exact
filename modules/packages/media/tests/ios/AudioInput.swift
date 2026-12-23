import AVFoundation

// The simulator may have no input device. Feed one second of samples to
// the recorder's AAC encoder and finalize the file only when stopped.
final class AVAudioRecorder: NSObject {
  var isMeteringEnabled = false {
    didSet { precondition(!isMeteringEnabled || isRecording, "Metering a stopped recorder") }
  }
  private var interrupted = false
  var isRecording: Bool { file != nil && !interrupted }
  @objc private func interrupt() { interrupted = true }
  private var measured = false
  func updateMeters() { measured = isMeteringEnabled }
  func peakPower(forChannel channel: Int) -> Float {
    measured && channel == 0 ? -6.0206 : -160
  }

  let url: URL
  private var file: AVAudioFile?

  init(url: URL, settings: [String: Any]) throws {
    self.url = url
    file = try AVAudioFile(forWriting: url, settings: settings)
    super.init()
    NotificationCenter.default.addObserver(
      self, selector: #selector(interrupt), name: .init("InterruptVoice"), object: nil)
  }

  func record(forDuration _: TimeInterval) -> Bool {
    guard let file,
      let samples = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: 48_000),
      let channel = samples.floatChannelData?[0]
    else { return false }
    samples.frameLength = samples.frameCapacity
    for i in 0..<Int(samples.frameLength) {
      channel[i] = 0.5 * sin(Float(i) * .pi / 60)
    }
    guard (try? file.write(from: samples)) != nil else { return false }
    DispatchQueue.main.async {
      NotificationCenter.default.post(name: .init("VoiceInputWritten"), object: nil)
    }
    return true
  }

  func stop() {
    file = nil
  }
}
