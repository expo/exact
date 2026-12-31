#if canImport(UIKit)
  import UIKit
#else
  import AppKit
#endif

@MainActor @inline(__always) func installLines<Delegate: NSTextContentStorageDelegate>(
  _ manager: NSTextLayoutManager?, _ enabled: Bool, _ make: @autoclosure () -> Delegate,
  width: ReferenceWritableKeyPath<Delegate, CGFloat?>
) {
  guard let content = manager?.textContentManager as? NSTextContentStorage,
    content.delegate == nil || content.delegate is Delegate,
    enabled != (content.delegate != nil)
  else { return }
  let delegate = enabled ? make() : nil
  let key = Unmanaged.passUnretained(Delegate.self as AnyObject).toOpaque()
  objc_setAssociatedObject(content, key, delegate, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  content.delegate = delegate
  delegate?[keyPath: width] = manager?.textContainer?.size.width
  refreshParagraphs(content)
}

// TextKit caches the delegate's paragraph even after its container changes width.
@MainActor @inline(__always) func resizeLines<Delegate: NSTextContentStorageDelegate>(
  _ manager: NSTextLayoutManager?, _ cached: ReferenceWritableKeyPath<Delegate, CGFloat?>
) {
  guard let content = manager?.textContentManager as? NSTextContentStorage,
    let delegate = content.delegate as? Delegate,
    let width = manager?.textContainer?.size.width, delegate[keyPath: cached] != width
  else { return }
  delegate[keyPath: cached] = width
  refreshParagraphs(content)
}

@MainActor private func refreshParagraphs(_ content: NSTextContentStorage) {
  if let storage = content.textStorage {
    storage.beginEditing()
    storage.edited(.editedAttributes, range: NSRange(0..<storage.length), changeInLength: 0)
    storage.endEditing()
  }
}
