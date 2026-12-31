func openMacURL(_ url: URL, _ complete: @escaping (Bool) -> Void) {
  let configuration = NSWorkspace.OpenConfiguration()
  configuration.promptsUserIfNeeded = false
  NSWorkspace.shared.open(url, configuration: configuration) { app, error in
    DispatchQueue.main.async { complete(app != nil && error == nil) }
  }
}

@MainActor func handoffMacURL(_ host: SessionView, _ url: URL, _ report: @escaping (String) -> Void)
{
  host.externalLinks.handoff(url) { report($0 ? "opened" : "failed") }
}
