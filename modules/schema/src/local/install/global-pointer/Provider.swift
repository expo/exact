import AppKit
import ExactAppModules
import ExactModules
import os

final class GlobalPointerModule: ExactModule {
  typealias Stream = AsyncThrowingStream<GlobalPointerEvent, Error>
  private struct Reader {
    let output: Stream.Continuation
    let retired = OSAllocatedUnfairLock(initialState: false)
  }

  private var readers = [UInt64: Reader]()
  private var recording: UUID?
  private var monitor: Any?

  func startListening(
    context: CallContext, args: LocalGlobalPointer_StartListeningArgs
  ) async throws -> Bool {
    prune()
    if recording == nil { recording = UUID() }
    connect()
    return recording != nil
  }

  func stopListening(
    context: CallContext, args: LocalGlobalPointer_StopListeningArgs
  ) async throws -> Bool {
    disconnect()
    return true
  }

  func presses(context: CallContext) -> Stream {
    prune()
    let (stream, output) = Stream.makeStream(bufferingPolicy: .bufferingOldest(64))
    let reader = Reader(output: output)
    readers[context.requestId] = reader
    output.onTermination = { [weak self, retired = reader.retired] _ in
      retired.withLock { $0 = true }
      Task { @MainActor in self?.prune() }
    }
    connect()
    return stream
  }

  // A new read can arrive before the last reader's cleanup runs on the main actor.
  private func prune() {
    guard !readers.isEmpty else { return }
    for (id, reader) in readers where reader.retired.withLock({ $0 }) {
      readers[id] = nil
    }
    if readers.isEmpty { disconnect() }
  }

  private func connect() {
    guard let recording, !readers.isEmpty, monitor == nil else { return }
    monitor = NSEvent.addGlobalMonitorForEvents(matching: [
      .leftMouseDown, .leftMouseUp, .rightMouseDown, .rightMouseUp, .otherMouseDown, .otherMouseUp,
    ]) { [weak self] event in
      guard let self, self.recording == recording else { return }
      self.send(event)
    }
    if monitor == nil {
      finish(throwing: ModuleCallError.declaredRefusal(reason: "Could not monitor mouse buttons."))
    }
  }

  private func send(_ event: NSEvent) {
    // Quartz already measures from the top left of the primary display.
    guard let point = event.cgEvent?.location else {
      return finish(throwing: ModuleCallError.declaredRefusal(reason: "Missing pointer location."))
    }
    let down =
      event.type == .leftMouseDown || event.type == .rightMouseDown
      || event.type == .otherMouseDown
    let button = event.buttonNumber
    let flags = event.modifierFlags
    let age = ProcessInfo.processInfo.systemUptime - event.timestamp
    let value = GlobalPointerEvent(
      kind: down ? "down" : "up", screenX: point.x, screenY: point.y,
      button: Double(button == 1 ? 2 : button == 2 ? 1 : button),
      shiftKey: flags.contains(.shift), ctrlKey: flags.contains(.control),
      altKey: flags.contains(.option), metaKey: flags.contains(.command),
      time: (Date().timeIntervalSince1970 - age) * 1000)
    for (id, reader) in readers {
      if case .dropped = reader.output.yield(value) {
        readers[id] = nil
        reader.output.finish(
          throwing: ModuleCallError.custom(code: "OverflowError", message: "Pointer stream full."))
      }
    }
    if readers.isEmpty { disconnect() }
  }

  private func disconnect() {
    recording = nil
    if let monitor { NSEvent.removeMonitor(monitor) }
    monitor = nil
  }

  private func finish(throwing error: Error? = nil) {
    disconnect()
    for reader in readers.values { reader.output.finish(throwing: error) }
    readers.removeAll()
  }

  override func destroy() { finish() }
}
