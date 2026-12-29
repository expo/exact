import QuickLook
import UIKit

@MainActor
private final class FilePreview: QLPreviewController, QLPreviewControllerDataSource,
  @MainActor QLPreviewControllerDelegate
{
  var file: ShownFile!

  func numberOfPreviewItems(in controller: QLPreviewController) -> Int { 1 }

  func previewController(_ controller: QLPreviewController, previewItemAt index: Int)
    -> QLPreviewItem
  {
    file.url as NSURL
  }

  func previewControllerDidDismiss(_ controller: QLPreviewController) {
    file.copies.retire()
  }

  override func viewDidDisappear(_ animated: Bool) {
    super.viewDidDisappear(animated)
    if isBeingDismissed || presentingViewController == nil { file.copies.retire() }
  }
}

extension SessionView {
  func showFile(_ path: String, _ title: String) {
    guard let window, !window.isHidden, var presenter = window.rootViewController else {
      return ShownFile.refused()
    }
    while let next = presenter.presentedViewController {
      guard !(next is QLPreviewController), !next.isBeingDismissed else {
        return ShownFile.refused()
      }
      presenter = next
    }
    let files = ExactAppFiles(home: NSHomeDirectory(), mac: nil)
    guard presenter.viewIfLoaded?.window === window, !presenter.isBeingPresented,
      let file = try? ShownFile(path, title, files, resources: Bundle.main.bundleURL)
    else { return ShownFile.refused() }
    let preview = FilePreview()
    preview.file = file
    preview.dataSource = preview
    preview.delegate = preview
    presenter.present(preview, animated: true)
  }
}

@MainActor func previewCommands(_: SessionView) -> FilePreviewCommand { .init() }
