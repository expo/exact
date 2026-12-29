import ExactAppModules
import ExactModules

final class ExactAppIconModule: ExactModule {
  func appIcon(context _: CallContext, args _: ExactAppIcon_AppIconArgs) async throws -> AppIcon {
    AppIcon(available: false, icon: nil, icons: [])
  }

  func setAppIcon(context _: CallContext, args _: ExactAppIcon_SetAppIconArgs) async throws
    -> AppIcon
  {
    throw ModuleCallError.declaredRefusal(reason: "Alternate icons are unavailable on macOS.")
  }
}
