import ExactAppModules
import ExactModules

#if os(macOS)
  import AppKit
#else
  import UIKit
#endif

final class WindowResizeModule: ExactModule {
  typealias Stream = AsyncThrowingStream<WindowResize, Error>
  private var readers = [UUID: Stream.Continuation]()
  private var state = WindowResize(active: false, completed: 0)
  private var stop: (() -> Void)?

  func windowResize(context call: CallContext) -> Stream {
    let (stream, reader) = Stream.makeStream(bufferingPolicy: .bufferingOldest(16))
    if readers.isEmpty {
      do {
        try observe(call)
      } catch {
        reader.finish(throwing: error)
        return stream
      }
    }
    let id = UUID()
    readers[id] = reader
    reader.onTermination = { [weak self] _ in
      Task { @MainActor in
        guard let self else { return }
        self.readers[id] = nil
        if self.readers.isEmpty { self.disconnect() }
      }
    }
    reader.yield(state)
    return stream
  }

  private func observe(_ call: CallContext) throws {
    #if os(macOS)
      let window = try context.window(call)
      let center = NotificationCenter.default
      let tokens = [
        NSWindow.willStartLiveResizeNotification, NSWindow.didEndLiveResizeNotification,
      ]
      .map { name in
        center.addObserver(forName: name, object: window, queue: .main) { [weak self] _ in
          MainActor.assumeIsolated {
            self?.update(name == NSWindow.willStartLiveResizeNotification)
          }
        }
      }
      stop = { tokens.forEach(center.removeObserver) }
      update(window.inLiveResize)
    #else
      guard #available(iOS 26.0, *) else {
        throw ModuleCallError.declaredRefusal(reason: "windowResize needs iOS 26 or later.")
      }
      let scene = try context.windowScene(call)
      let token = scene.observe(\.effectiveGeometry, options: [.initial, .new]) {
        [weak self] scene, _ in
        MainActor.assumeIsolated { self?.update(scene.effectiveGeometry.isInteractivelyResizing) }
      }
      stop = { token.invalidate() }
    #endif
  }

  private func update(_ active: Bool) {
    guard active != state.active else { return }
    state = WindowResize(active: active, completed: state.completed + (active ? 0 : 1))
    for reader in readers.values {
      if case .dropped = reader.yield(state) {
        reader.finish(
          throwing: ModuleCallError.declaredRefusal(reason: "Window resize stream overflow."))
      }
    }
  }

  private func disconnect() {
    stop?()
    stop = nil
    state = WindowResize(active: false, completed: 0)
  }

  override func destroy() {
    disconnect()
    for reader in readers.values { reader.finish() }
    readers.removeAll()
  }
}
