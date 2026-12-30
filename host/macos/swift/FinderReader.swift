@_spi(LaunchFile) import ExactAppModules

@MainActor func prepareMacViewer(_ url: URL) async throws -> (SessionView) -> Void {
  let file = try await ExactSDKHost.openLaunchFile(url)
  return { view in
    let host = AppModuleHost.owned(by: view)
    let services = host.services as? ExactSDKHost ?? ExactSDKHost(anchor: view)
    host.services = services
    do {
      try services.registerLaunchFile(file)
    } catch {
      view.presentRefusal("Could not attach the file. Close this window and open the file again.")
    }
  }
}
