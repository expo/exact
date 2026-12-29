import UIKit

@MainActor func screenOrientation(_ view: SessionView) -> UInt32 {
  guard let scene = view.window?.windowScene else { return 0 }
  return screenBits(
    scene.effectiveGeometry.interfaceOrientation, pad: UIDevice.current.userInterfaceIdiom == .pad)
}

// Safari measures from landscape-primary on iPad and portrait-primary on iPhone.
func screenBits(_ direction: UIInterfaceOrientation, pad: Bool) -> UInt32 {
  let kind: UInt32
  let turns: UInt32
  switch direction {
  case .portrait: (kind, turns) = (0, 0)
  case .landscapeRight: (kind, turns) = (2, 1)
  case .portraitUpsideDown: (kind, turns) = (1, 2)
  case .landscapeLeft: (kind, turns) = (3, 3)
  default: return 0
  }
  return (kind | (pad ? turns ^ 1 : turns) << 2) << 21
}
