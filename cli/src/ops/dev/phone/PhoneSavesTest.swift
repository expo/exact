import UIKit

// The scene that PhoneSaves.swift drives, with only the state that decides when a save may apply.
@MainActor final class SessionView: UIView {
  struct Failure { let text: String }
  struct Publication { var unapplied = false }
  struct Dialogs { var moving = false }
  var session = UnsafeMutableRawPointer(bitPattern: 1)
  var publication = Publication(), dialogues = Dialogs()
  var failure: Failure?, refusedChanges = 0
  var presentationIsSettled = true, afterPresentation: (() -> Void)?
  func take() {}
  func sessionError() -> String { "The dialog was still moving." }
}

@MainActor final class ScreenController: UIViewController {
  var sessions = [SessionView()]
}

@MainActor let screen = ScreenController()

func later(_ body: @escaping @MainActor () -> Void) {
  DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { MainActor.assumeIsolated(body) }
}

@MainActor func exact_phone_save(
  _: UnsafeMutableRawPointer, _ plan: UnsafePointer<UInt8>?, _ length: Int,
  _: UnsafePointer<UInt8>?, _ sites: Int
) -> Bool {
  let host = screen.sessions[0]
  switch String(decoding: UnsafeBufferPointer(start: plan, count: length), as: UTF8.self) {
  case "large":
    return sites == 5 * 1024 * 1024
  case "no sites":
    guard sites == 0 else { return false }
    // The next save arrives while a dialog opens.
    host.dialogues.moving = true
    later { host.dialogues.moving = false }
  default:
    guard !host.dialogues.moving else { return false }
    // The save after this one waits for a presentation, and its scene goes away.
    later {
      host.presentationIsSettled = false
      later { later { screen.sessions = [] } }
    }
  }
  return true
}

@main struct PhoneSavesTest {
  @MainActor static func main() {
    if CommandLine.arguments.contains("--fragments") {
      Task {
        do {
          let payload = Data(0...255)
          var next = payload[...]
          let read = try await readPhoneBytes(payload.count) { limit in
            let part = next.prefix(min(3, limit))
            next = next.dropFirst(part.count)
            return part
          }
          guard read == payload else { exit(1) }
          let large = try await readPhoneBytes(5 * 1024 * 1024 + 1) { limit in
            guard (1...65536).contains(limit) else { exit(1) }
            return Data(repeating: 42, count: limit)
          }
          guard large.count == 5 * 1024 * 1024 + 1 else { exit(1) }
          exit(0)
        } catch {
          print("Fragmented read failed: \(error)")
          exit(1)
        }
      }
    } else {
      startLiveDevReloader(screen)
    }
    RunLoop.main.run()
  }
}
