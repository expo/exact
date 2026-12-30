import AVFAudio
import ExactAppModules
import ExactCalls
import ExactModules
import UIKit

final class TransportModule: ExactModule, ExactCallAudio {
  private var last: Task<Void, Error>?
  private var audioActive = false
  func callAudio(_ session: AVAudioSession, active: Bool) {
    audioActive = active
  }

  func signalCall(context: CallContext, args: LocalTransport_SignalCallArgs) async throws {
    precondition(audioActive)
    let port = CommandLine.arguments.last!
    let scenes = UIApplication.shared.connectedScenes.count
    let url = URL(string: "http://127.0.0.1:\(port)/\(args.kind)/\(args.id)/\(scenes)")!
    // Preserve the order of transport calls across concurrent HTTP connections.
    let previous = last
    let send = Task {
      try await previous?.value
      _ = try await URLSession.shared.data(from: url)
      UserDefaults.standard.set(true, forKey: args.kind)
    }
    last = send
    try await send.value
  }
}
