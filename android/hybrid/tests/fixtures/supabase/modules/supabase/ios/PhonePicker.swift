import ExactAppModules
import PhotosUI
import UniformTypeIdentifiers

import struct ExactModules.CallContext

@MainActor
private final class Picker: NSObject, PHPickerViewControllerDelegate {
  let api: Project
  let reply: ExactSDKReply<String>

  init(_ api: Project, _ reply: ExactSDKReply<String>) {
    self.api = api
    self.reply = reply
  }

  func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
    picker.dismiss(animated: true) { [api, reply] in
      guard let item = results.first?.itemProvider else {
        reply.send("")
        return
      }
      item.loadFileRepresentation(forTypeIdentifier: UTType.image.identifier) { url, error in
        let result = Result {
          guard let url else { throw error ?? Failure.invalid }
          return try api.keepPhoto(url)
        }
        Task { @MainActor in
          switch result {
          case .success(let name): reply.send(name)
          case .failure(let error): reply.fail(error)
          }
        }
      }
    }
  }
}

extension SupabaseModule {
  func choosePhoto(context: CallContext, args: LocalSupabase_ChoosePhotoArgs) async throws -> String
  {
    try await self.context.present(context) { presenter, reply in
      var options = PHPickerConfiguration()
      options.filter = .images
      options.preferredAssetRepresentationMode = .current
      let picker = PHPickerViewController(configuration: options)
      let delegate = Picker(api, reply)
      picker.delegate = delegate
      presenter.present(picker, animated: true)
      return { [delegate] in
        withExtendedLifetime(delegate) { picker.dismiss(animated: false) }
      }
    }
  }
}
