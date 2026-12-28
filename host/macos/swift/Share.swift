import AppKit

/// Assemble a single acknowledged command before entering the system picker.
@MainActor final class MacShare: NSObject, @MainActor NSSharingServicePickerDelegate {
  /// Whether a toolbar item needs a view of its own, so that the picker can open beside it.
  static let anchorsItems = true

  private var decoder = AppleShareDecoder()
  private var subject = ""
  private(set) var picker: NSSharingServicePicker?

  func apply(_ host: SessionView, _ kind: UInt32, _ arg: UInt32) {
    let request = decoder.read(kind, arg)
    guard kind == 15 else { return }
    guard let request, present(request, in: host) else {
      AppleShareDecoder.refused()
      return
    }
  }

  private func present(_ request: AppleShareDecoder.Request, in host: SessionView) -> Bool {
    guard let owner = macInputWindow(host), let content = owner.contentView else { return false }
    guard var items = request.initialItems() else { return false }
    func picture(_ id: UInt32) -> NSImage? {
      guard let view = host.mountedPictureView(id, in: owner), let pixels = picturePixels(view)
      else { return nil }
      let image = NSImage(size: view.bounds.size)
      image.addRepresentation(pixels)
      if !request.title.isEmpty { image.accessibilityDescription = request.title }
      return image
    }
    for id in request.pictures {
      guard let image = picture(id) else { return false }
      items.append(image)
    }
    guard !items.isEmpty else { return false }
    if let id = request.preview.node {
      guard let image = picture(id) else { return false }
      let title = request.title.isEmpty ? nil : request.title
      items = items.map {
        NSPreviewRepresentingActivityItem(item: $0, title: title, image: image, icon: nil)
      }
    }
    // Capturing a picture can run layout. Choose the anchor after the last capture.
    func anchor(_ id: UInt32) -> (NSView, NSRect)? {
      guard let view = host.mountedPictureView(id, in: owner) else { return nil }
      let rect = view.visibleContentBounds
      return rect.isEmpty ? nil : (view, rect)
    }
    let source =
      request.origin.flatMap { anchor($0) ?? toolbarAnchor($0, owner) }
      ?? request.pictures.lazy.compactMap(anchor).first
    let (view, rect) =
      source ?? (
        content, NSRect(x: content.bounds.midX, y: content.bounds.midY, width: 1, height: 1)
      )
    let next = NSSharingServicePicker(items: items)
    next.delegate = self
    subject = request.title
    picker = next
    next.show(relativeTo: rect, of: view, preferredEdge: .minY)
    return true
  }

  /// ShareToolbar.swift replaces this in an app with a toolbar.
  @inline(__always) private func toolbarAnchor<T>(_: T, _: NSWindow) -> (NSView, NSRect)? { nil }

  func sharingServicePicker(
    _ sender: AppKit.NSSharingServicePicker, didChoose service: NSSharingService?
  ) {
    guard sender === picker else { return }
    if !subject.isEmpty { service?.subject = subject }
    picker = nil
    subject = ""
  }
}
