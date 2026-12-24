import AVFoundation

/// Plays one source at a time. Its owner says when the app shows and hides.
@MainActor final class AudioPlayer {
  private(set) var player: AVPlayer?
  /// Called before the player makes a sound.
  var activate: (() -> Void)?
  /// Receives an event with the source that it belongs to.
  var report: ((SceneNativeEvent, String) -> Void)?
  private var center: [NSObjectProtocol] = []
  private var observers: [NSKeyValueObservation] = []
  private var source = ""
  /// Counts the sources, so that a late callback of an earlier one is dropped.
  private var load = 0
  private var paused = true
  private var looping = false
  private var ended = false
  /// The system stopped the player. Only a new Play starts it again.
  private var held = false
  /// The app has seen the player run since its last stop.
  private var running = false
  private enum Phase { case suspended, foreground, background }
  private var phase = Phase.suspended
  private var rate: Float = 1

  /// Pause until `resume`, or play on in the background. Neither is a stop for the app.
  func suspend(playingOn: Bool) {
    holdIfStopped()
    if playingOn, let player, !paused, Self.isAudible(player) {
      phase = .background
      return
    }
    phase = .suspended
    player?.pause()
  }

  func resume() {
    let suspended = phase == .suspended
    phase = .foreground
    if suspended && !paused { play() }
  }

  private func play() {
    guard let player, !ended, !held else { return }
    if Self.isAudible(player) { activate?() }
    player.rate = rate
  }

  private static func isAudible(_ player: AVPlayer) -> Bool {
    !player.isMuted && player.volume > 0
  }

  func configure(
    source: String, flags: UInt32, volume: Float, rate: Float, bundle: URL = Bundle.main.bundleURL
  ) {
    let changed = self.source != source
    let previousRate = self.rate
    let pressedPlay = paused && flags & 1 == 0
    if changed { unload() }
    self.source = source
    paused = flags & 1 != 0
    looping = flags & 2 != 0
    self.rate = rate
    if pressedPlay { held = false }
    if changed && !source.isEmpty {
      guard let url = Self.url(source, bundle: bundle) else { return send(.mediaerror) }
      install(url)
    }
    guard let player else { return }
    let muted = flags & 4 != 0
    let wasSilent = !Self.isAudible(player)
    if player.isMuted != muted { player.isMuted = muted }
    if player.volume != volume { player.volume = volume }
    if pressedPlay && ended {
      ended = false
      player.seek(to: .zero)
    }
    // Defer a new Play to the foreground. Leave a system pause on the continuing item alone.
    if phase == .background && (changed || paused || (player.rate != 0 && (muted || volume == 0))) {
      phase = .suspended
    }
    if paused || phase == .suspended {
      if paused && (running || player.rate != 0) { stopped() }
      if player.rate != 0 { player.pause() }
    } else if phase == .foreground && (changed || pressedPlay) {
      play()
    } else if player.rate != 0 {
      if wasSilent && Self.isAudible(player) { activate?() }
      if previousRate != rate { player.rate = rate }
    }
  }

  private func install(_ url: URL) {
    let item = AVPlayerItem(url: url)
    let player = AVPlayer(playerItem: item)
    // The end is handled here, so that a rate of zero always is a stop.
    player.actionAtItemEnd = .none
    self.player = player
    observe(AVPlayerItem.didPlayToEndTimeNotification, item) { $0.reachedEnd() }
    guard MediaPlayback.audioReports else { return }
    observe(AVPlayerItem.failedToPlayToEndTimeNotification, item) { $0.send(.mediaerror) }
    let current = load
    observers = [
      player.observe(\.timeControlStatus) { [weak self] _, _ in
        self?.later(current) { $0.statusChanged() }
      },
      item.observe(\.status) { [weak self] item, _ in
        guard item.status == .failed else { return }
        self?.later(current) { $0.send(.mediaerror) }
      },
    ]
  }

  /// Run on the main queue, unless another source is loaded by then.
  nonisolated private func later(
    _ load: Int, _ handle: @escaping @MainActor (AudioPlayer) -> Void
  ) {
    DispatchQueue.main.async { [weak self] in
      guard let self, self.load == load else { return }
      handle(self)
    }
  }

  private func observe(
    _ name: Notification.Name, _ item: AVPlayerItem, _ handle: @escaping (AudioPlayer) -> Void
  ) {
    let current = load
    center.append(
      NotificationCenter.default.addObserver(forName: name, object: item, queue: .main) {
        [weak self] _ in
        MainActor.assumeIsolated {
          guard let self, self.load == current else { return }
          handle(self)
        }
      })
  }

  private func reachedEnd() {
    guard let player else { return }
    if looping { return player.seek(to: .zero) }
    ended = true
    running = false
    player.pause()
    send(.ended)
  }

  private func statusChanged() {
    guard let player, phase != .suspended else { return }
    if player.timeControlStatus == .paused { return holdIfStopped() }
    // Waiting for data is neither.
    guard player.timeControlStatus == .playing, !running, !ended else { return }
    held = false
    running = true
    send(.play)
  }

  /// Headphones that come off, a call and another app all stop a player that should run.
  private func holdIfStopped() {
    guard let player, player.rate == 0, phase != .suspended, !paused, !ended, !held,
      player.currentItem?.status != .failed
    else { return }
    held = true
    stopped()
  }

  private func stopped() {
    running = false
    send(.pause)
  }

  /// Report after the scene update or the callback that is running now.
  private func send(_ event: SceneNativeEvent) {
    guard MediaPlayback.audioReports else { return }
    later(load) { [source] in $0.report?(event, source) }
  }

  /// Forget the source and what the system did to it.
  func stop() {
    unload()
    paused = true
    held = false
  }

  private func unload() {
    center.forEach(NotificationCenter.default.removeObserver)
    center = []
    observers = []
    player?.pause()
    player?.replaceCurrentItem(with: nil)
    player = nil
    source = ""
    load += 1
    ended = false
    running = false
  }

  deinit {
    center.forEach(NotificationCenter.default.removeObserver)
    player?.pause()
    player?.replaceCurrentItem(with: nil)
  }

  static func url(_ source: String, bundle: URL = Bundle.main.bundleURL) -> URL? {
    if let url = URL(string: source), let scheme = url.scheme?.lowercased(), scheme != "app" {
      guard ["https", "http"].contains(scheme), url.host?.isEmpty == false else { return nil }
      return url
    }
    var path = source
    if path.hasPrefix("app:/") {
      path.removeFirst(5)
      let files = ExactAppFiles(home: NSHomeDirectory(), mac: nil)
      // A missing file must not play a bundled one with the same name.
      let folder = String(decoding: path.utf8.prefix { $0 != UInt8(ascii: "/") }, as: UTF8.self)
      if files.root(folder) != nil { return files.url(source) }
    }
    while path.hasPrefix("./") { path.removeFirst(2) }
    guard !path.contains(":") else { return nil }
    return ExactAppFiles.bundledMedia(path, in: bundle)
  }
}
