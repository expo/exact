import Foundation

struct ScannedLine: Equatable {
  let outcome, text: String
}

struct LocalScanner_ScanLineArgs { let languages: [String] }
struct CallContext {}
enum ModuleCallError: Error { case busy(resource: String) }
enum Access { case video, camera, authorized, denied, notDetermined }
enum AVCaptureDevice {
  static func authorizationStatus(for type: Access) -> Access {
    precondition(DataScannerViewController.isSupported)
    return .notDetermined
  }
}

protocol DataScannerViewControllerDelegate {}
protocol UIAdaptivePresentationControllerDelegate {}
enum RecognizedItem {
  struct Text { let transcript: String }
  case text(Text)
}

@MainActor
final class UIPresentationController {
  unowned let presentedViewController: DataScannerViewController
  weak var delegate: LineScan?
  init(_ scanner: DataScannerViewController) { presentedViewController = scanner }
}

@MainActor
final class DataScannerViewController {
  enum ScanningUnavailable: Error { case unsupported }
  enum Style { case pageSheet }
  var modalPresentationStyle: Style?
  enum Kind { case text(languages: [String]) }
  nonisolated static let isSupported = CommandLine.arguments.last != "unsupported"
  static let isAvailable: Bool = {
    precondition(CommandLine.arguments.last != "denied")
    return CommandLine.arguments.last != "unavailable"
  }()
  weak var delegate: LineScan?
  lazy var presentationController: UIPresentationController? = .init(self)
  weak var presentingViewController: ExactModule?
  var started = false
  var stopped = 0
  var dismissed = false
  var dismissal: (() -> Void)?

  init(recognizedDataTypes: [Kind], recognizesMultipleItems: Bool, isHighlightingEnabled: Bool) {
    precondition(!["unsupported", "denied", "unavailable"].contains(CommandLine.arguments.last!))
    guard case .text(["ja-JP"]) = recognizedDataTypes.first else { fatalError() }
    precondition(recognizesMultipleItems && isHighlightingEnabled)
  }

  func startScanning() throws {
    precondition(modalPresentationStyle == .pageSheet && !started)
    started = true
    if CommandLine.arguments.last == "startError" { throw ScanningUnavailable.unsupported }
  }
  func stopScanning() { stopped += 1 }
  func dismiss(animated: Bool, completion: (() -> Void)? = nil) {
    dismissed = true
    dismissal = completion
  }
}

@MainActor
final class ExactSDKReply<Value> {
  var answers: [Value] = []
  func send(_ value: Value) { answers.append(value) }
}

@MainActor
class ExactModule {
  var context: ExactModule { self }
  var shown: DataScannerViewController!
  var ready: (() -> Void)?
  let mode = CommandLine.arguments.last!
  var previous: (LineScan, DataScannerViewController, ExactSDKReply<ScannedLine>)?

  func request(_ permission: Access, for call: CallContext) async throws -> Bool {
    mode != "denied"
  }

  func present(
    _ scanner: DataScannerViewController, animated: Bool, completion: @escaping () -> Void
  ) {
    if mode == "refused" { return }
    scanner.presentingViewController = self
    shown = scanner
    ready = completion
  }

  func present(
    _ call: CallContext, start: (ExactModule, ExactSDKReply<ScannedLine>) throws -> () -> Void
  ) async throws -> ScannedLine {
    let reply = ExactSDKReply<ScannedLine>()
    let cancel = try start(self, reply)
    precondition(mode != "refused", "A refused presentation left the call pending")
    defer { withExtendedLifetime(cancel) {} }
    let scanner = shown!
    let owner = scanner.delegate!
    let sheet = scanner.presentationController!
    if mode == "early" { cancel() }
    ready!()
    ready = nil
    precondition(scanner.started == (mode != "early"))
    if mode == "cancel" { cancel() }
    if mode == "cancel" || mode == "early" {
      owner.dataScanner(scanner, didTapOn: .text(.init(transcript: "late")))
      precondition(scanner.stopped == 1 && scanner.dismissed)
      scanner.dismissal?()
      precondition(reply.answers.isEmpty)
      throw CancellationError()
    }
    if mode == "lost" {
      owner.dataScanner(scanner, becameUnavailableWithError: .unsupported)
    }
    if mode == "lost" || mode == "startError" {
      precondition(scanner.stopped == 1 && reply.answers.isEmpty)
      scanner.dismissal!()
      precondition(reply.answers == [ScannedLine(outcome: "unavailable", text: "")])
    } else if let (old, closed, first) = previous {
      let late = RecognizedItem.text(.init(transcript: "late"))
      old.dataScanner(closed, didTapOn: late)
      owner.dataScanner(closed, didTapOn: late)
      precondition(closed.stopped == 1 && first.answers.count == 1 && reply.answers.isEmpty)
      owner.dataScanner(scanner, didTapOn: .text(.init(transcript: "本文")))
      owner.dataScanner(scanner, didTapOn: .text(.init(transcript: "second")))
      precondition(reply.answers.isEmpty && scanner.stopped == 1)
      scanner.dismissal!()
      precondition(reply.answers == [ScannedLine(outcome: "picked", text: "本文")])
    } else {
      previous = (owner, scanner, reply)
      sheet.delegate!.presentationControllerDidDismiss(sheet)
      precondition(reply.answers == [ScannedLine(outcome: "cancelled", text: "")])
    }
    return reply.answers[0]
  }
}

@main
struct Check {
  @MainActor static func main() async throws {
    let module = ScannerModule()
    let mode = module.mode
    let args = LocalScanner_ScanLineArgs(languages: ["ja-JP"])
    if mode == "picked" {
      let first = try await module.scanLine(context: CallContext(), args: args)
      precondition(first.outcome == "cancelled")
    }
    do {
      let line = try await module.scanLine(context: CallContext(), args: args)
      let outcome = ["unsupported", "startError", "lost"].contains(mode) ? "unavailable" : mode
      precondition(line.outcome == outcome)
    } catch ModuleCallError.busy(resource: "presentation") {
      precondition(mode == "refused")
    } catch is CancellationError {
      precondition(mode == "early" || mode == "cancel")
    }
  }
}
