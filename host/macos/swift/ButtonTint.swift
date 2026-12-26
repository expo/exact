/// The app's own accent, from the design's `AccentColor`.
private let appAccent: (light: UInt32, dark: UInt32)? = {
  guard let value = Bundle.main.object(forInfoDictionaryKey: "ExactAccentColor") else { return nil }
  guard let pair = value as? [UInt32], pair.count == 2 else {
    preconditionFailure("Rebuild the app with a light and dark ExactAccentColor pair")
  }
  return (pair[0], pair[1])
}()

/// The nearest `accent-color`, or else the app's own accent. Without either, the system's stays.
func macButtonAccent(_ snapshot: Snapshot, _ id: UInt32) -> (light: UInt32, dark: UInt32)? {
  var current: UInt32? = id
  while let node = current {
    if let scope: ExactSceneColourScope = snapshot.row(node, .colourscope) {
      switch SceneScopeAccent(rawValue: scope.accent) {
      case .rgba: return (scope.light, scope.dark)
      case .auto: return appAccent
      default: break
      }
    }
    current = UInt32(exactly: snapshot.parent(node))
  }
  return appAccent
}

/// AppKit draws the pressed bezel and picks a dark or a light caption from `bezelColor`.
/// `applyAccent` has already taken the tint from a disabled button.
@MainActor func tintMacButton(_ face: MacButtonFace, _ snapshot: Snapshot, _ id: UInt32) {
  guard face.faceSpec.bezel == .accent, face.cell.isBordered, face.cell.isEnabled else { return }
  var color = NSColor.controlAccentColor
  if let (light, dark) = macButtonAccent(snapshot, id) {
    // Two dynamic colours are equal only when their names are.
    color = NSColor(name: "\(light) \(dark)") {
      packedNSColor(macAppearanceIsDark($0) ? dark : light)
    }
  }
  let button = NSButton()
  button.cell = face.cell
  guard button.bezelColor != color else { return }
  button.bezelColor = color
  face.invalidateDisplay()
}

/// A changed `accent-color` reaches the buttons below it, whose own rows stay the same.
@MainActor func retintMacButtons(_ host: SessionView, _ snapshot: Snapshot, _ revision: Revision) {
  var scopes = revision.scopes.map(\.node)
  for row in revision.removals where row.table == SceneTable.colourscope.rawValue {
    scopes.append(UInt32(truncatingIfNeeded: row.key))
  }
  guard !scopes.isEmpty else { return }
  for id in snapshot.subtree(scopes) {
    guard let control = host.views[id] as? SceneControlView else { continue }
    if let face = control.subviews.lazy.compactMap({ $0 as? MacButtonFace }).first {
      tintMacButton(face, snapshot, id)
    }
    if macHasMaterial(snapshot, id) {
      applyAppMaterialOnBox(control, id, snapshot, host, closed: false)
    }
  }
}
