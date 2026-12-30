import Foundation
import PhotosUI
import UniformTypeIdentifiers

// PhotosUI is opened for the first picker and is not linked: iOS 27 opens about 1,000 more
// libraries for it, which would delay the first line of the app. A Swift name of its classes would
// link it again, so they are looked up, and a delegate gets objects without a type.
private func photoClass(_ name: String) -> AnyClass? {
  dlopen("/System/Library/Frameworks/PhotosUI.framework/PhotosUI", RTLD_LAZY)
  return NSClassFromString(name)
}

@MainActor private func photoFilter(_ type: UTType) -> __PHPickerFilter? {
  guard let found = photoClass("PHPickerFilter") else { return nil }
  let filters = unsafeBitCast(found, to: __PHPickerFilter.Type.self)
  return type == .image ? filters.images : filters.videos
}

@MainActor
private func photos(_ types: [UTType], _ flags: UInt32) -> PHPickerViewController? {
  guard flags & 1024 != 0, types == [.image] || types == [.movie],
    let settings = photoClass("PHPickerConfiguration"),
    let picker = photoClass("PHPickerViewController")
  else { return nil }
  let config = unsafeBitCast(settings, to: __PHPickerConfiguration.Type.self).init()
  config.filter = photoFilter(types[0])
  config.selectionLimit = flags & 32 != 0 ? 0 : 1
  config.selection = .ordered
  config.preferredAssetRepresentationMode = .current
  return unsafeBitCast(picker, to: PHPickerViewController.Type.self).init(__configuration: config)
}

/// The files of `results`, which are `PHPickerResult`s, and the kind that `picker` offered.
@MainActor private func picked(_ results: NSArray, by picker: PHPickerViewController)
  -> ([NSItemProvider], UTType)
{
  let videos = picker.__configuration.filter?.isEqual(photoFilter(.movie)) == true
  let providers = results.value(forKey: "itemProvider") as! [NSItemProvider]
  return (providers, videos ? .movie : .image)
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
    picker.setValue(input, forKey: "delegate")
    // The delegate clears itself before ending the sheet to import a selection.
    return (NSWindow(contentViewController: picker), { picker.__delegate != nil })
  }

  extension MacFilePicker {
    @objc(picker:didFinishPicking:)
    func picker(_ picker: PHPickerViewController, didFinishPicking results: NSArray) {
      guard let sheet, sheet.contentViewController === picker else { return }
      picker.__delegate = nil
      sheet.sheetParent?.endSheet(sheet)
      let (providers, kind) = picked(results, by: picker)
      finish(sheet, cancelled: results.count == 0) { imports in
        try await imports.copy { directory in
          try await PickedFiles.copyPickedPhotos(providers, as: kind, to: directory)
        }
      }
    }
  }
#else
  @MainActor func photoPicker(_ input: SceneFilePicker, _ types: [UTType], _ flags: UInt32)
    -> UIViewController?
  {
    guard let picker = photos(types, flags) else { return nil }
    picker.setValue(input, forKey: "delegate")
    picker.presentationController?.delegate = input
    return picker
  }

  extension SceneFilePicker: UIAdaptivePresentationControllerDelegate {
    func presentationControllerDidDismiss(_ controller: UIPresentationController) {
      cancel(controller.presentedViewController)
    }

    @objc(picker:didFinishPicking:)
    func picker(_ picker: PHPickerViewController, didFinishPicking results: NSArray) {
      guard let request, request.picker === picker else { return }
      picker.dismiss(animated: true)
      if results.count == 0 { return cancel(picker) }
      guard request.beginImport(picker) else { return }
      let complete = completion(request)
      let (providers, kind) = picked(results, by: picker)
      Task {
        let directory = PickedFiles.directory(under: FileManager.default.temporaryDirectory)
        do {
          let files = try await PickedFiles.copyPickedPhotos(providers, as: kind, to: directory)
          complete(.success(files))
        } catch {
          complete(.failure(error))
        }
      }
    }
  }
#endif
