import AppKit
import ExactAppModules
import ExactModules

@MainActor struct SystemLanguageModel {
  enum Reason { case deviceNotEligible, appleIntelligenceNotEnabled, modelNotReady }
  enum Availability: Equatable {
    case available
    case unavailable(Reason)
  }
  static var `default` = Self(availability: .available)
  let availability: Availability
}

@MainActor struct LanguageModelSession {
  let model: SystemLanguageModel
  let instructions: String
  struct Snapshot: Sendable { let content: String }
  struct Refused: Error {}

  func streamResponse(to prompt: String) -> AsyncThrowingStream<Snapshot, Error> {
    precondition(instructions == "Briefly")
    return AsyncThrowingStream { output in
      if prompt == "empty" {
        output.yield(.init(content: ""))
        output.finish()
        return
      }
      output.yield(.init(content: "A"))
      switch prompt {
      case "finish":
        output.yield(.init(content: "AB"))
        output.finish()
      case "fail":
        output.finish(throwing: Refused())
      case "wait":
        output.onTermination = { _ in }
      default:
        fatalError("Started a request without a foreground, available model")
      }
    }
  }
}

final class ForegroundApp: NSApplication {
  override var isActive: Bool { true }
}

@main struct Offline {
  @MainActor static func main() async throws {
    _ = ForegroundApp.shared
    let window = NSWindow(
      contentRect: .init(x: 0, y: 0, width: 80, height: 80),
      styleMask: [.titled], backing: .buffered, defer: false)
    window.orderFront(nil)
    defer { window.orderOut(nil) }
    let host = ExactSDKHost(anchor: window.contentView!)
    let module = ExactLanguageModelModule(context: .init())
    func call(_ id: UInt64) -> CallContext {
      let call = CallContext(
        sessionId: 1, generation: 1, owner: 1, requestId: id,
        origin: .app, userActivation: false, foreground: true)
      host.begin(call) { true }
      host.bind(module.context, call, grants: [])
      return call
    }
    func ask(_ id: UInt64, _ prompt: String) -> AsyncStream<LanguageModelResponse> {
      module.promptStreaming(
        context: call(id), args: .init(instructions: "Briefly", prompt: prompt))
    }
    func last(_ stream: AsyncStream<LanguageModelResponse>) async -> LanguageModelResponse? {
      var result: LanguageModelResponse?
      for await snapshot in stream { result = snapshot }
      return result
    }
    for (failure, reason) in [
      (SystemLanguageModel.Reason.deviceNotEligible, ModelReason.deviceNotEligible),
      (.appleIntelligenceNotEnabled, .notEnabled), (.modelNotReady, .modelNotReady),
    ] {
      SystemLanguageModel.default = .init(availability: .unavailable(failure))
      let status = try await module.availability(context: call(1), args: .init())
      precondition(status == .init(availability: .unavailable, reason: reason, leavesDevice: false))
      let end = await last(ask(2, "blocked"))
      precondition(end?.state == .unavailable)
    }
    SystemLanguageModel.default = .init(availability: .available)
    let status = try await module.availability(context: call(3), args: .init())
    precondition(status == .init(availability: .available, reason: nil, leavesDevice: false))
    let done = await last(ask(4, "finish"))
    precondition(done == .init(state: .complete, text: "AB"))
    let empty = await last(ask(10, "empty"))
    precondition(empty == .init(state: .failed, text: ""))
    let failed = await last(ask(5, "fail"))
    precondition(failed?.state == .failed)
    var reader = ask(6, "wait").makeAsyncIterator()
    let first = await reader.next()
    precondition(first == .init(state: .generating, text: "A"))
    NotificationCenter.default.post(name: NSApplication.willResignActiveNotification, object: NSApp)
    let aborted = await reader.next()
    precondition(aborted?.state == .aborted)
    let end = await reader.next()
    precondition(end == nil)
    let waiting = ask(8, "wait")
    let producer = module.requests[8]!
    let page = Task {
      for await sample in waiting {
        precondition(sample.state == .generating)
        withUnsafeCurrentTask { $0?.cancel() }
      }
    }
    await page.value
    precondition(producer.isCancelled)
    await producer.value
    precondition(module.requests.isEmpty)
    window.orderOut(nil)
    let hidden = await last(ask(7, "hidden"))
    precondition(hidden?.state == .aborted)
  }
}
