import Foundation
import ObjectiveC

extension SessionView: AppWorkerOwner {
  private var queryKey: UnsafeRawPointer {
    unsafeBitCast(AppWorker.self, to: UnsafeRawPointer.self)
  }

  fileprivate var queries: AppWorker? {
    get { objc_getAssociatedObject(self, queryKey) as? AppWorker }
    set {
      objc_setAssociatedObject(self, queryKey, newValue, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    }
  }

  func workerDidWake(_ wake: AppWorker.Wake, refused: Bool) {
    guard queries?.wake === wake else { return }
    take()
  }
}

@MainActor func installIbexCarrier(_ screen: ScreenController, _ view: SessionView) {
  view.queries = AppWorker(owner: view, plan: .init(start: nil, count: 0), ibc: Data())
}

@MainActor func closeIbexCarrierHost(_ view: SessionView) {
  view.queries = nil
}

@MainActor func pumpIbexCarrier(_ view: SessionView) -> Bool {
  guard let session = view.session else { return false }
  guard let worker = view.queries, exact_mac_calls_pump(worker.raw, session) else {
    view.refuse("The Rust query worker stopped. Reopen this screen.")
    return false
  }
  return false
}
