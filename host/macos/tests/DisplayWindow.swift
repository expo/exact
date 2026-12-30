// The app reads four of the settings and no colour scheme.
private let readsWindowContent = false
private let readsScreen = false
private let readsOrientation = false
private let readsNativeChain = false
private let readsFullscreen = false
private let readsScreenReader = false
private let readsColorScheme = false
private let macLaunchAppearance: NSAppearance? = nil

struct ExactWindowRect {
  let x, y, width, height: Float
}
let readsAuxiliary = false
struct ExactWindowFrames {
  let session, content, display: ExactWindowRect
  let content_safe: ExactSafeAreaInsets
  let page_zoom: Double
  let auxiliary: (ExactWindowRect, ExactWindowRect)
  let reads_auxiliary: Bool
}
