#if os(macOS)
  import AppKit
#else
  import UIKit
#endif

/// Only a game in a product with model sends owns a download controller.
@MainActor final class ModelCanvas: ModelCanvasBase {
  private var downloads: WorldModels?

  private func cancelModels() {
    downloads?.close()
    downloads = nil
  }

  #if os(macOS)
    override func viewDidMoveToWindow() {
      if window == nil { cancelModels() }
      super.viewDidMoveToWindow()
    }

    override func closeHandle() {
      cancelModels()
      super.closeHandle()
    }

    override func fail(_ message: String, _ reasons: [String] = []) {
      cancelModels()
      super.fail(message, reasons)
    }
  #else
    override func didMoveToWindow() {
      if window == nil { cancelModels() }
      super.didMoveToWindow()
    }

    override func drainWorldOutputs() {
      super.drainWorldOutputs()
      if handle == nil { cancelModels() }
    }
  #endif

  fileprivate func sendModel(
    _ place: String, _ address: String?, _ answer: @escaping WorldModels.Answer
  ) {
    guard let handle, window != nil, !bounds.isEmpty else {
      return answer(false, "Show the game before changing a model.")
    }
    var view = superview
    while let parent = view {
      if parent.isHidden { return answer(false, "Show the game before changing a model.") }
      view = parent.superview
    }
    let url = address.flatMap { URL(string: $0) }
    guard address == nil || url != nil else {
      return answer(false, "Use an HTTPS address for the model.")
    }
    let controller = downloads ?? WorldModels()
    downloads = controller
    controller.send(handle, place: place, url: url, answer: answer)
  }
}

extension SessionView {
  func drainModelCalls() {
    guard let session else { return }
    var node: UInt32 = 0
    var generation: UInt32 = 0
    var place: UnsafePointer<UInt8>?
    var url: UnsafePointer<UInt8>?
    var count = 0
    var length = 0
    while let request = takeWorldModel(session, &node, &generation, &place, &count, &url, &length) {
      // Removal or replacement can answer synchronously during a scene apply.
      let finish: WorldModels.Answer = { [weak self] shown, error in
        DispatchQueue.main.async { [weak self] in
          let live = self?.session == session ? session : nil
          let bytes = Array((error ?? "").utf8)
          let changed = bytes.withUnsafeBufferPointer {
            answerWorldModel(live, request, shown, error == nil ? nil : $0.baseAddress, $0.count)
          }
          if changed { self?.take() }
        }
      }
      guard let place, let world = views[node] as? ModelCanvas, !world.isHidden,
        snapshot?.node(node)?.generation == generation
      else {
        finish(false, "Show the game before changing a model.")
        continue
      }
      let name = String(decoding: UnsafeBufferPointer(start: place, count: count), as: UTF8.self)
      let address = url.map {
        String(decoding: UnsafeBufferPointer(start: $0, count: length), as: UTF8.self)
      }
      world.sendModel(name, address, finish)
    }
  }
}
