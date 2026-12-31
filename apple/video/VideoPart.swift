import AVFoundation

/// What watches one player for its part. It stops when it is released.
private final class PartObservers {
  let player: AVQueuePlayer
  var center: [NSObjectProtocol] = []
  var rate: NSKeyValueObservation?
  /// Hears when a part ends whose next part starts there.
  var seam: Any?
  var queued: (item: AVPlayerItem, change: NSKeyValueObservation)?

  init(_ player: AVQueuePlayer) { self.player = player }

  func dropSeam() {
    if let seam { player.removeTimeObserver(seam) }
    seam = nil
  }

  deinit {
    dropSeam()
    center.forEach(NotificationCenter.default.removeObserver)
  }
}

/// Plays the part of a file between `startTime` and `endTime`, and then the part that the app set
/// meanwhile. Both Apple hosts keep the same player and layer across a change of part.
@MainActor private final class VideoPart {
  struct Span: Equatable {
    var start = 0.0
    var end = Double.infinity

    func contains(_ time: Double) -> Bool { time >= start && time < end }
    /// Whether `next` goes on where this part ends.
    func meets(_ next: Span) -> Bool { abs(next.start - end) < 0.001 }
  }

  static let key = unsafeBitCast(VideoPart.self, to: UnsafeRawPointer.self)

  private unowned let view: SceneVideoView
  private(set) var span = Span()
  private var next: Span?
  /// What the app asked for last.
  private var asked = Span()
  private var loops = false
  /// The player stands at the end of its part. Play then starts the part again.
  private(set) var rests = false
  /// The system pressed Play at the end. The clock of the player stands there until it is set again.
  private var starts = false
  /// A move has not arrived yet.
  private var moves = false
  private var observers: PartObservers?

  private init(_ view: SceneVideoView) { self.view = view }

  static func of(_ view: SceneVideoView) -> VideoPart? {
    objc_getAssociatedObject(view, key) as? VideoPart
  }

  /// Takes the part off the source, where the engine puts the bits of its start and end.
  static func take(_ view: SceneVideoView, _ raw: String, _ flags: UInt32) -> String {
    let fields = raw.components(separatedBy: "\0")
    let cut = flags & 1024 != 0 && fields.count > 2
    guard let part = of(view) ?? (cut ? VideoPart(view) : nil) else { return raw }
    objc_setAssociatedObject(view, key, part, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    part.loops = flags & 2 != 0
    // Without its times a video goes on with the whole file as its next part.
    guard cut else {
      part.asked = Span()
      return raw
    }
    let times = fields.suffix(2).map { UInt64($0, radix: 16).map(Double.init(bitPattern:)) }
    let span = Span(start: times[0] ?? 0, end: times[1] ?? .infinity)
    if span.start >= 0, span.end > span.start { part.asked = span }
    return fields.dropLast(2).joined(separator: "\0")
  }

  /// A player for another file starts with the part that the app asks for.
  func enter(_ player: AVQueuePlayer?) {
    starts = false
    (span, next, rests, moves, observers) = (asked, nil, false, false, nil)
    guard let player else { return }
    watch(player)
    follow()
  }

  private func watch(_ player: AVQueuePlayer) {
    let observers = PartObservers(player)
    func observe(
      _ name: Notification.Name, _ handle: @escaping @MainActor (VideoPart) -> Void
    ) {
      observers.center.append(
        NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) {
          [weak self] note in
          let item = note.object as? AVPlayerItem
          MainActor.assumeIsolated {
            if let self, let item, item === self.observers?.player.currentItem { handle(self) }
          }
        })
    }
    observe(AVPlayerItem.didPlayToEndTimeNotification) { $0.reachedEnd() }
    observe(AVPlayerItem.timeJumpedNotification) { $0.jumped() }
    // The system can start a player that stands at the end of its part.
    observers.rate = player.observe(\.rate) { [weak self] player, _ in
      guard player.rate != 0 else { return }
      DispatchQueue.main.async {
        guard let self, self.observers?.player === player, self.rests else { return }
        self.begin()
        self.starts = true
      }
    }
    self.observers = observers
  }

  /// The app set other times. While the video plays, the new part waits for the end of this one.
  /// Otherwise it starts now, and `goesOn` says whether it plays.
  func change(paused: Bool) -> (start: Double, goesOn: Bool)? {
    // The first bounds can arrive while the whole file is already playing.
    if observers == nil, let player = view.player {
      watch(player)
      if let item = player.currentItem, item.duration.isNumeric {
        rests = item.currentTime() >= item.duration
      }
    }
    crossed()
    defer { follow() }
    guard asked != (next ?? span) else {
      return rests && loops && !paused ? (span.start, true) : nil
    }
    discardQueued()
    next = nil
    guard asked != span else { return nil }
    if !paused && !rests {
      next = asked
      return nil
    }
    span = asked
    return (span.start, !paused)
  }

  /// Where a move to `time` ends. One into the next part starts that part at once.
  func within(_ time: Double) -> Double {
    crossed()
    // A seek can finish the current part itself. Requeue on arrival if it still has time left.
    discardQueued()
    if let next, next.contains(time) { (span, self.next) = (next, nil) }
    rests = view.player?.rate == 0 && time >= span.end
    moves = true
    follow()
    // A time between two frames shows the first one of the part.
    let first = span.start > 0 ? span.start + 0.001 : 0
    let length = observers?.player.currentItem?.duration.seconds ?? .nan
    let end = length > 0 ? min(length, span.end) : span.end
    return min(max(first, time), end - 0.001)
  }

  private func discardQueued() {
    guard let observers, let queued = observers.queued else { return }
    observers.queued = nil
    observers.player.actionAtItemEnd = .pause
    observers.player.remove(queued.item)
  }

  /// Seeking before insertion lets the queue decode the new picture while the old part plays.
  private func prepare(_ next: Span, after item: AVPlayerItem) {
    guard let observers, observers.queued == nil,
      let asset = item.asset as? AVURLAsset, asset.url.isFileURL,
      next.start < item.duration.seconds,
      item.currentTime().seconds < min(span.end, item.duration.seconds) - 0.001
    else { return }
    let queue = observers.player
    let target = AVPlayerItem(asset: asset)
    guard queue.canInsert(target, after: item) else { return }
    if next.end.isFinite {
      target.forwardPlaybackEndTime = CMTime(seconds: next.end - 0.001, preferredTimescale: 90_000)
    }
    let start = CMTime(seconds: next.start, preferredTimescale: 90_000)
    target.seek(to: start, toleranceBefore: .zero, toleranceAfter: .zero) { _ in }
    let change = queue.observe(\.currentItem) { [weak self, weak target] _, _ in
      DispatchQueue.main.async {
        guard let self, let target, self.observers?.queued?.item === target else { return }
        self.crossed()
      }
    }
    observers.queued = (target, change)
    queue.insert(target, after: item)
  }

  /// Brings the end of the item and what happens there in line with the parts.
  func follow() {
    guard let player = observers?.player, let item = player.currentItem else { return }
    observers?.dropSeam()
    let joined = next.map(span.meets) ?? false
    if let next, !joined, !moves, !rests { prepare(next, after: item) }
    let queued = observers?.queued != nil
    // A stop holds the last picture. An advancing queue needs the full audio interval.
    let end = (joined ? next!.end : span.end) - (queued ? 0 : 0.001)
    // Stop the clock at the boundary even when the main queue is busy. Setting .pause
    // while the player already stands at the end can drop the item from the queue.
    player.actionAtItemEnd = rests || moves ? .none : (queued ? .advance : .pause)
    // An item ends at once if it is past its new end, so on the way back that waits for the
    // arrival.
    if item.status != .readyToPlay || item.currentTime().seconds < end {
      let time = end.isFinite ? CMTime(seconds: end, preferredTimescale: 90_000) : .invalid
      if item.forwardPlaybackEndTime != time { item.forwardPlaybackEndTime = time }
    }
    guard joined else { return }
    let seam = NSValue(time: CMTime(seconds: span.end, preferredTimescale: 90_000))
    observers?.seam = player.addBoundaryTimeObserver(forTimes: [seam], queue: .main) {
      [weak self] in
      MainActor.assumeIsolated {
        self?.crossed()
        self?.follow()
      }
    }
  }

  func arrived() {
    moves = false
    defer { starts = false }
    guard let player = observers?.player, let item = player.currentItem else { return }
    let (time, length) = (item.currentTime().seconds, item.duration.seconds)
    if player.rate != 0, time >= span.end - 0.002 || time >= length {
      // The end of a player that moved there can be over before its arrival is known.
      return reachedEnd()
    }
    follow()
    guard starts else { return }
    let rate = player.rate
    player.rate = 0
    player.rate = rate
  }

  private func begin() { view.seek(to: span.start, notify: false) }

  /// The player went on into the next part. An update of the view can come before the word of that.
  private func crossed() {
    guard let next, let observers, !moves else { return }
    if let queued = observers.queued {
      guard observers.player.currentItem === queued.item else { return }
      observers.queued = nil
      observers.player.actionAtItemEnd = .pause
    } else {
      guard span.meets(next), observers.player.currentTime().seconds >= span.end - 0.001 else {
        return
      }
    }
    advance(to: next)
  }

  private func advance(to next: Span) {
    reportEnd(view, goesOn: true)
    (span, self.next) = (next, nil)
  }

  private func reachedEnd() {
    guard view.resumeAt == nil else { return }
    if let queued = observers?.queued {
      guard queued.item === observers?.player.currentItem else { return }
      crossed()
    }
    if let next {
      advance(to: next)
    } else if !loops {
      rests = true
      observers?.player.pause()
      follow()
      return reportEnd(view, goesOn: false)
    }
    begin()
    observers?.player.play()
  }

  /// The system's own controls move the player anywhere in the file.
  private func jumped() {
    crossed()
    guard view.resumeAt == nil, let time = observers?.player.currentTime().seconds,
      time < span.start - 0.2 || time > span.end + 0.1
    else { return }
    movePoster(view)
    if next?.contains(time) == true { view.seek(to: time, notify: false) } else { begin() }
  }
}

@MainActor func takePart(_ view: SceneVideoView, _ raw: String, _ flags: UInt32) -> String {
  VideoPart.take(view, raw, flags)
}
@MainActor func forgetPart(_ view: SceneVideoView) {
  objc_setAssociatedObject(view, VideoPart.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
}
@MainActor func playsPart(_ view: SceneVideoView) -> Bool { VideoPart.of(view) != nil }
@MainActor func enterPart(_ view: SceneVideoView, _ player: AVQueuePlayer?) {
  VideoPart.of(view)?.enter(player)
}
@MainActor func followVideoPart(_ view: SceneVideoView) { VideoPart.of(view)?.follow() }
@MainActor func changePart(_ view: SceneVideoView, paused: Bool) -> (start: Double, goesOn: Bool)? {
  VideoPart.of(view)?.change(paused: paused)
}
@MainActor func withinPart(_ view: SceneVideoView, _ time: CMTime) -> CMTime {
  guard let part = VideoPart.of(view) else { return time }
  return CMTime(seconds: part.within(time.seconds), preferredTimescale: 90_000)
}
@MainActor func partArrived(_ view: SceneVideoView) { VideoPart.of(view)?.arrived() }
@MainActor func partRests(_ view: SceneVideoView) -> Bool? { VideoPart.of(view)?.rests }

// The clock can run outside the part while a seek or an end notification is pending.
@MainActor func partTime(_ view: SceneVideoView?, _ seconds: Double) -> Double {
  guard let part = view.flatMap(VideoPart.of) else { return seconds }
  return max(part.span.start, min(seconds, part.span.end))
}

// VideoPoster.swift replaces this in an app with a poster.
@MainActor private func movePoster<T>(_: T) {}

// VideoReports.swift replaces this in an app that handles a playback event of a video.
@MainActor private func reportEnd<T>(_: T, goesOn: Bool) {}
