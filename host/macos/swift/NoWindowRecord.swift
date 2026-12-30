@inline(__always) func waitsForMacRestoration(_ app: ExactMacAppDelegate) -> Bool { false }
@inline(__always) func finishMacRestoration(_ app: ExactMacAppDelegate) {}
@inline(__always) func restoredMacPrimary(_ app: ExactMacAppDelegate, _ incoming: String?)
  -> ExactWindow?
{ nil }
@inline(__always) func enableMacRestoration(_ window: ExactWindow, primary: Bool) {}
@inline(__always) func restoreMacValues(_ host: SessionView, _ raw: UnsafeMutableRawPointer) {}
@inline(__always) func invalidateMacValues(_ host: SessionView) {}
