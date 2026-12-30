import ExactClipboard

@MainActor func privatePaste(_ host: SessionView, _ scene: Snapshot) -> (
  generation: UInt64, wire: String
)? {
  var wire: (generation: UInt64, wire: String)?
  AppModuleHost.attached(to: host)?.forEachModule { module in
    if wire == nil {
      wire = exactClipboardItems(
        module, session: UInt64(scene.header.session))
    }
  }
  return wire
}
