import UIKit
import UniformTypeIdentifiers

extension ShareFiles {
  func activityFile(_ url: URL) -> Any {
    let provider = NSItemProvider()
    let type = UTType(filenameExtension: url.pathExtension) ?? .data
    provider.suggestedName = url.lastPathComponent
    provider.registerFileRepresentation(
      forTypeIdentifier: type.identifier, fileOptions: [], visibility: .all
    ) { receive in
      receive(url, false, nil)
      return nil
    }
    return provider
  }
}
