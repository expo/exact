extension AccountOriginStartup {
  func sceneDidBecomeActive(_ scene: UIScene) {
    guard let view = mounted, let session = view.session else { return }
    NSTimeZone.resetSystemTimeZone()
    tzset()
    switch exact_account_view_refresh_wall_clock(session) {
    case 1: view.take()
    case 0: break
    default: view.refuse(view.sessionError())
    }
  }
}
