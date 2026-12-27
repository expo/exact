import AppKit
import ExactAppModules
import UniformTypeIdentifiers

import struct ExactModules.CallContext

extension SupabaseModule {
  func choosePhoto(context: CallContext, args: LocalSupabase_ChoosePhotoArgs) async throws -> String
  {
    let file: URL? = try await self.context.present(context) { window, reply in
      let panel = NSOpenPanel()
      panel.allowedContentTypes = [.jpeg, .png, .webP, .heic]
      panel.beginSheetModal(for: window) { answer in
        reply.send(answer == .OK ? panel.url : nil)
      }
      return { panel.cancel(nil) }
    }
    guard let file else { return "" }
    return try await api.locked { [api] in try api.keepPhoto(file) }
  }
}
