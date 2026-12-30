import AppKit

@MainActor func waitsForFinder(_ app: ExactMacAppDelegate) -> Bool {
  (app.windowRegistryStorage as? MacWindowRegistry)?.files.pending ?? 0 > 0
}

@MainActor func primaryOpensFile(_ app: ExactMacAppDelegate) -> Bool {
  (app.windowRegistryStorage as? MacWindowRegistry)?.files.primary ?? false
}

struct MacFileOpens {
  var primary = false
  var pending = 0
  var nextOrigin = NSPoint.zero
}

extension ExactMacAppDelegate {
  @MainActor func openFinderFiles(_ urls: [URL]) {
    let types =
      Bundle.main.object(forInfoDictionaryKey: "CFBundleDocumentTypes")
      as? [[String: Any]] ?? []
    var files: [(URL, String)] = []
    for url in urls {
      let ext = url.pathExtension.lowercased()
      if let action = types.first(where: { $0["ExactFileExtension"] as? String == ext })?[
        "ExactFileAction"] as? String
      {
        files.append((url, action))
      } else {
        // AppKit expects its documents before the launch finishes.
        NSDocumentController.shared.openDocument(withContentsOf: url, display: true) {
          _, _, error in
          if let error { NSApp.presentError(error) }
        }
      }
    }
    guard !files.isEmpty else { return }
    let registry = windowRegistryStorage as? MacWindowRegistry ?? MacWindowRegistry()
    windowRegistryStorage = registry
    registry.files.pending += 1
    Task {
      var failed: [String] = []
      for (url, action) in files {
        do {
          let attach = try await prepareMacViewer(url)
          @MainActor func prepare(_ window: ExactWindow, _ view: SessionView) {
            window.title = url.lastPathComponent
            registry.files.nextOrigin = window.cascadeTopLeft(from: registry.files.nextOrigin)
            attach(view)
          }
          if !started {
            registry.files.primary = true
            startIfNeeded(at: action, prepare: prepare)
          } else if let appHandle {
            _ = registry.openAuxiliaryWindow(
              planData: planData, url: action, title: url.lastPathComponent,
              size: ExactWindow.openingRect.size, reuse: false,
              epoch: exact_app_auth_epoch(appHandle),
              placement: .separate, prepare: prepare)
          }
        } catch {
          failed.append(url.lastPathComponent)
        }
      }
      registry.files.pending -= 1
      if registry.files.pending == 0 { startIfNeeded() }
      if !failed.isEmpty {
        let alert = NSAlert()
        alert.messageText = "Could not open " + failed.joined(separator: ", ")
        alert.informativeText = "Check that you can read the files and try again."
        if let window = NSApp.orderedWindows.first(where: {
          $0 is ExactWindow && $0.isVisible && !$0.isMiniaturized && $0.attachedSheet == nil
        }) {
          alert.beginSheetModal(for: window, completionHandler: nil)
        } else {
          alert.runModal()
        }
      }
    }
  }
}
