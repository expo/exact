import AVFAudio

/// A short sound leaves the category chosen by a player or recorder in place.
func activateSoundSession(longForm: Bool) throws {
  let session = AVAudioSession.sharedInstance()
  let category: AVAudioSession.Category = soundSession.playback ? .playback : .ambient
  let options: AVAudioSession.CategoryOptions = soundSession.mixes ? .mixWithOthers : []
  let policy: AVAudioSession.RouteSharingPolicy =
    longForm && category == .playback && !soundSession.mixes ? .longFormAudio : .default
  if longForm || [.ambient, .soloAmbient].contains(session.category),
    session.category != category || session.categoryOptions != options
      || session.routeSharingPolicy != policy || session.mode != .default
  {
    try session.setCategory(category, mode: .default, policy: policy, options: options)
  }
  try session.setActive(true)
}
