@MainActor func readPlatformPaint(_ pages: UniformPages) {
  guard let host = pages.host else { return }
  exact_uniform_platform_paint(pages.view, Unmanaged.passUnretained(host).toOpaque()) {
    context, node, ink, output in
    MainActor.assumeIsolated {
      guard let context, let output else { return false }
      let host = Unmanaged<SessionView>.fromOpaque(context).takeUnretainedValue()
      guard let snapshot = host.snapshot, let pair = platformPair(host, snapshot, node, ink)
      else { return false }
      (output[0], output[1]) = pair
      return true
    }
  }
}
