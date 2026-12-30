extension AccountOriginStartup {
  func sceneDidBecomeActive(_ scene: UIScene) {
    refreshWallClock(self, clockChanged: false)
  }
}
