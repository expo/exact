import AppKit

extension SessionView {
  func postShareAnswer(_ ticket: UInt64, _ result: String) -> Bool {
    guard !retired else { return true }
    guard let session, let scene = snapshot, let root = scene.order.first,
      let node = scene.node(root)
    else { return false }
    let target = ExactSceneTarget(
      revision: scene.header.revision, node: root, generation: node.generation)
    guard
      postAppNativeEventWithRequest(
        session, target, SceneNativeEvent.shareend.rawValue,
        ticket, result, scene)
    else { return false }
    take()
    return true
  }
}

/// Both AppKit delegates are weak. A composer can outlive the picker that opened it.
@MainActor final class MacShareResults {
  var pending: [ObjectIdentifier: MacShareService] = [:]

  func observe(
    _ host: SessionView, _ ticket: UInt64?, _ picker: NSSharingServicePicker,
    _ retire: (@MainActor () -> Void)?
  )
    -> NSSharingServicePickerDelegate?
  {
    guard ticket != nil || retire != nil else { return nil }
    let observer = MacShareService(host, ticket, picker, retire)
    pending[ObjectIdentifier(observer)] = observer
    return observer
  }

  func refuse(_ host: SessionView, _ ticket: UInt64?) {
    if let ticket { ShareAnswer(host, ticket).finish("failed") }
  }
}

@MainActor
final class MacShareService: NSObject, @MainActor NSSharingServicePickerDelegate,
  @MainActor NSSharingServiceDelegate
{
  private weak var sharing: MacShare?
  private weak var picker: NSSharingServicePicker?
  private let answer: ShareAnswer?
  private var retire: (@MainActor () -> Void)?
  private weak var service: NSSharingService?
  private var retainedService: NSSharingService?
  private var transferKey: UnsafeRawPointer {
    UnsafeRawPointer(Unmanaged.passUnretained(self).toOpaque())
  }

  init(
    _ host: SessionView, _ ticket: UInt64?, _ picker: NSSharingServicePicker,
    _ retire: (@MainActor () -> Void)?
  ) {
    sharing = host.sharing
    self.picker = picker
    self.retire = retire
    answer = ticket.map { ShareAnswer(host, $0) }
  }

  func sharingServicePicker(
    _ sender: AppKit.NSSharingServicePicker, didChoose choice: NSSharingService?
  ) {
    guard sender === picker, sender === sharing?.picker else { return }
    sharing?.sharingServicePicker(sender, didChoose: choice)
    guard let choice else { return finish("cancelled") }
    service = choice
    if choice.delegate == nil { choice.delegate = self }
    if retire != nil {
      // The service can outlive the window or disappear without a final callback.
      objc_setAssociatedObject(choice, transferKey, self, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      sharing?.results.pending[ObjectIdentifier(self)] = nil
    } else {
      retainedService = choice
    }
  }

  func sharingServicePicker(
    _ sender: AppKit.NSSharingServicePicker, delegateFor choice: NSSharingService
  )
    -> NSSharingServiceDelegate?
  {
    guard sender === picker else { return nil }
    service = choice
    return self
  }

  func sharingService(_ sender: NSSharingService, didShareItems _: [Any]) {
    if sender === service { finish("completed") }
  }

  func sharingService(_ sender: NSSharingService, didFailToShareItems _: [Any], error: Error) {
    guard sender === service else { return }
    finish((error as? CocoaError)?.code == .userCancelled ? "cancelled" : "failed")
  }

  private func finish(_ result: String) {
    picker = nil
    if let service, retire != nil {
      objc_setAssociatedObject(service, transferKey, nil, .OBJC_ASSOCIATION_ASSIGN)
    }
    service = nil
    retainedService = nil
    sharing?.results.pending[ObjectIdentifier(self)] = nil
    retire?()
    retire = nil
    answer?.finish(result)
  }

  deinit {
    if retire != nil { answer?.finish("failed") }
  }
}
