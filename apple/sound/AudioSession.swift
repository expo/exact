import AVFAudio

/// A short sound leaves the category chosen by a player or recorder in place.
func activateSoundSession(longForm: Bool) throws {
  let session = AVAudioSession.sharedInstance()
  let category: AVAudioSession.Category = soundSession.playback ? .playback : .ambient
  let ambient = [.ambient, .soloAmbient].contains(session.category)
  if longForm && category == .playback && !soundSession.mixes {
    try session.setCategory(.playback, mode: .default, policy: .longFormAudio)
  } else if longForm || (ambient && session.category != category) {
    try session.setCategory(category, options: soundSession.mixes ? [.mixWithOthers] : [])
  }
  try session.setActive(true)
}
