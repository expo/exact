import CoreSpotlight

func spotlightActivity(_ activities: some Collection<NSUserActivity>) -> NSUserActivity? {
  activities.first { $0.activityType == CSSearchableItemActionType }
}

@MainActor func spotlightLaunch(_ activity: NSUserActivity?) -> String? {
  guard let activity, !CommandLine.arguments.contains("--two") else { return nil }
  return spotlightLocation(activity)
}

@MainActor func continueSpotlight(_ screen: ScreenController, _ activity: NSUserActivity) -> Bool {
  guard activity.activityType == CSSearchableItemActionType else { return false }
  guard
    screen.soleSession != nil
      || screen.sessions.isEmpty && !CommandLine.arguments.contains("--two"),
    let route = spotlightLocation(activity)
  else { return true }
  screen.open(route)
  return true
}
