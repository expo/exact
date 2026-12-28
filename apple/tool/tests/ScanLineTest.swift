import Foundation

struct ScannedLine: Equatable {
  let outcome, text: String
}

struct LocalScanner_ScanLineArgs { let languages: [String] }
struct CallContext {}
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
  var stopped = 0
  var dismissal: (() -> Void)?

  init(recognizedDataTypes: [Kind], recognizesMultipleItems: Bool, isHighlightingEnabled: Bool) {
    precondition(CommandLine.arguments.last == "picked")
    guard case .text(["ja-JP"]) = recognizedDataTypes.first else { fatalError() }
    precondition(recognizesMultipleItems && isHighlightingEnabled)
  }

  func startScanning() throws { precondition(modalPresentationStyle == .pageSheet) }
  func stopScanning() { stopped += 1 }
  func dismiss(animated: Bool, completion: (() -> Void)? = nil) { dismissal = completion }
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
  var previous: (LineScan, DataScannerViewController, ExactSDKReply<ScannedLine>)?

  func request(_ permission: Access, for call: CallContext) async throws -> Bool {
    CommandLine.arguments.last != "denied"
  }

  func present(_ scanner: DataScannerViewController, animated: Bool, completion: () -> Void) {
    shown = scanner
    completion()
  }

  func present(
    _ call: CallContext, start: (ExactModule, ExactSDKReply<ScannedLine>) -> () -> Void
  ) async throws -> ScannedLine {
    let reply = ExactSDKReply<ScannedLine>()
    let cancel = start(self, reply)
    defer { withExtendedLifetime(cancel) {} }
    let scanner = shown!
    let owner = scanner.delegate!
    let sheet = scanner.presentationController!
    if let (old, closed, first) = previous {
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
    let mode = CommandLine.arguments.last!
    let args = LocalScanner_ScanLineArgs(languages: ["ja-JP"])
    if mode == "picked" {
      let first = try await module.scanLine(context: CallContext(), args: args)
      precondition(first.outcome == "cancelled")
    }
    let line = try await module.scanLine(context: CallContext(), args: args)
    precondition(line.outcome == (mode == "unsupported" ? "unavailable" : mode))
  }
}
