import QuickLook
import UIKit

/// Lives as long as the controller that it fills. The copies of the file go with it at the latest.
private final class FilePreview: NSObject, QLPreviewControllerDataSource,
  @MainActor QLPreviewControllerDelegate
{
  static let key = unsafeBitCast(FilePreview.self, to: UnsafeRawPointer.self)
  let file: ShownFile
  init(_ file: ShownFile) { self.file = file }

  func numberOfPreviewItems(in controller: QLPreviewController) -> Int { 1 }

  func previewController(_ controller: QLPreviewController, previewItemAt index: Int)
    -> QLPreviewItem
  {
    file.url as NSURL
  }

  func previewControllerDidDismiss(_ controller: QLPreviewController) { file.copies.retire() }
}

extension SessionView {
  func showFile(_ path: String, _ title: String) {
    // QuickLook is opened here and is not linked: iOS 27 opens about 1,000 more libraries for it,
    // which would delay the first line of the app. Its class has to be looked up for that.
    dlopen("/System/Library/Frameworks/QuickLook.framework/QuickLook", RTLD_LAZY)
    guard let previews = NSClassFromString("QLPreviewController"),
      let window, !window.isHidden, var presenter = window.rootViewController
    else {
      return ShownFile.refused()
    }
    while let next = presenter.presentedViewController {
      guard !next.isKind(of: previews), !next.isBeingDismissed else {
        return ShownFile.refused()
      }
      presenter = next
    }
    let files = ExactAppFiles(home: NSHomeDirectory(), mac: nil)
    guard presenter.viewIfLoaded?.window === window, !presenter.isBeingPresented,
      let file = try? ShownFile(path, title, files, resources: Bundle.main.bundleURL)
    else { return ShownFile.refused() }
    let source = FilePreview(file)
    let preview = unsafeBitCast(previews, to: QLPreviewController.Type.self).init()
    objc_setAssociatedObject(preview, FilePreview.key, source, .OBJC_ASSOCIATION_RETAIN)
    preview.dataSource = source
    preview.delegate = source
    presenter.present(preview, animated: true)
  }
}

@MainActor func previewCommands(_: SessionView) -> FilePreviewCommand { .init() }
