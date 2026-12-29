import Foundation
import PhotosUI
import UniformTypeIdentifiers

protocol FilePhotoResult {
  var itemProvider: NSItemProvider { get }
}
extension PHPickerResult: FilePhotoResult {}

@MainActor
private func photos(_ types: [UTType], _ flags: UInt32) -> PHPickerViewController? {
  guard flags & 1024 != 0, types == [.image] || types == [.movie] else { return nil }
  var config = PHPickerConfiguration()
  config.filter = types == [.image] ? .images : .videos
  config.selectionLimit = flags & 32 != 0 ? 0 : 1
  config.selection = .ordered
  config.preferredAssetRepresentationMode = .current
  return PHPickerViewController(configuration: config)
}

extension PickedFiles {
  // Each representation lives only until its provider callback returns.
  @MainActor static func copyPickedPhotos(
    _ providers: [NSItemProvider], as kind: UTType, to directory: URL
  )
    async throws
    -> Self
  {
    do {
      var parts: [Part] = []
      for (index, provider) in providers.enumerated() {
        guard
          let type = provider.registeredContentTypes.first(where: {
            $0.conforms(to: kind)
          })
        else { throw CocoaError(.fileReadUnknown) }
        let part: Part = try await withCheckedThrowingContinuation { continuation in
          provider.loadFileRepresentation(forTypeIdentifier: type.identifier) { url, _ in
            continuation.resume(
              with: Result {
                guard let url else { throw CocoaError(.fileReadUnknown) }
                if index == 0 {
                  try FileManager.default.createDirectory(
                    at: directory, withIntermediateDirectories: true)
                }
                return try Part(url, at: index, in: directory)
              })
          }
        }
        parts.append(part)
      }
      return Self(directory: directory, parts: parts)
    } catch {
      await Task.detached { try? FileManager.default.removeItem(at: directory) }.value
      throw error
    }
  }
}

#if os(macOS)
  @MainActor func photoPanel(_ input: MacFilePicker, _ types: [UTType], _ flags: UInt32)
    -> (NSWindow, () -> Bool)?
  {
    guard let picker = photos(types, flags) else { return nil }
    picker.delegate = input
    // The delegate clears itself before ending the sheet to import a selection.
    return (NSWindow(contentViewController: picker), { picker.delegate != nil })
  }

  extension MacFilePicker: PHPickerViewControllerDelegate {
    func picker<Result: FilePhotoResult>(
      _ picker: PHPickerViewController, didFinishPicking results: [Result]
    ) {
      guard let sheet, sheet.contentViewController === picker else { return }
      picker.delegate = nil
      sheet.sheetParent?.endSheet(sheet)
      finish(sheet, cancelled: results.isEmpty) { imports in
        try await imports.copy { directory in
          try await PickedFiles.copyPickedPhotos(
            results.map(\.itemProvider),
            as: picker.configuration.filter == .videos ? .movie : .image, to: directory)
        }
      }
    }
  }
#else
  @MainActor func photoPicker(_ input: SceneFilePicker, _ types: [UTType], _ flags: UInt32)
    -> UIViewController?
  {
    guard let picker = photos(types, flags) else { return nil }
    picker.delegate = input
    picker.presentationController?.delegate = input
    return picker
  }

  extension SceneFilePicker: PHPickerViewControllerDelegate,
    UIAdaptivePresentationControllerDelegate
  {
    func presentationControllerDidDismiss(_ controller: UIPresentationController) {
      cancel(controller.presentedViewController)
    }

    func picker<Result: FilePhotoResult>(
      _ picker: PHPickerViewController, didFinishPicking results: [Result]
    ) {
      guard let request, request.picker === picker else { return }
      picker.dismiss(animated: true)
      if results.isEmpty { return cancel(picker) }
      guard request.beginImport(picker) else { return }
      let complete = completion(request)
      Task {
        let directory = PickedFiles.directory(under: FileManager.default.temporaryDirectory)
        do {
          let files = try await PickedFiles.copyPickedPhotos(
            results.map(\.itemProvider),
            as: picker.configuration.filter == .videos ? .movie : .image, to: directory)
          complete(.success(files))
        } catch {
          complete(.failure(error))
        }
      }
    }
  }
#endif
