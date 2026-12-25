import AVKit
import UIKit

/// The floating window of a video, which the app or AVKit's own button opens. The events follow
/// what the system reports, so each window gives one enter and one leave.
@MainActor final class VideoPicture: NSObject {
  private static let key = unsafeBitCast(VideoPicture.self, to: UnsafeRawPointer.self)

  private unowned let view: SceneVideoView
  private weak var host: SessionView?
  private let report: (SceneNativeEvent, String) -> Void
  /// AVKit's controls, which float their own picture.
  private weak var controls: AVPlayerViewController?
  /// The app's own request, over the layer of the view.
  private var window: AVPictureInPictureController?
  private var possible: NSKeyValueObservation?
  private var isOff = false
  /// A window of the app and one of AVKit can overlap while one takes over.
  private var open = 0
  /// The app has heard of the window.
  private var told = false
  /// The app closes the window itself, which can stop a video whose page is covered.
  private var closing = false
  private var plays = false
  /// Kept while a window is open, which can outlive the page of the video.
  private var shown: (view: SceneVideoView, visit: UInt64?)?
  private var retired = false

  private init(
    _ view: SceneVideoView, _ host: SessionView,
    _ report: @escaping (SceneNativeEvent, String) -> Void
  ) {
    (self.view, self.host, self.report) = (view, host, report)
  }

  static func of(_ view: UIView) -> VideoPicture? {
    objc_getAssociatedObject(view, key) as? VideoPicture
  }

  static func attach(
    _ view: SceneVideoView, _ host: SessionView, off: Bool,
    _ report: @escaping (SceneNativeEvent, String) -> Void
  ) {
    let picture = of(view) ?? VideoPicture(view, host, report)
    objc_setAssociatedObject(view, key, picture, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    guard picture.isOff != off else { return }
    picture.isOff = off
    if off { picture.close() }
    picture.controls?.allowsPictureInPicturePlayback = !off
  }

  /// The view goes on with another node.
  static func detach(_ view: UIView) {
    of(view)?.close()
    objc_setAssociatedObject(view, key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }

  /// The picture whose window is open. A session has one.
  static func current(_ host: SessionView) -> VideoPicture? {
    objc_getAssociatedObject(host, key) as? VideoPicture
  }

  private func hold(_ picture: VideoPicture?) {
    guard let host else { return }
    objc_setAssociatedObject(host, Self.key, picture, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }

  var isOpen: Bool { shown != nil }
  /// The app's window shows the view's own layer, which then covers AVKit's picture.
  var needsLayer: Bool { window != nil }

  func adopt(_ controls: AVPlayerViewController) {
    guard self.controls !== controls else { return }
    self.controls = controls
    controls.delegate = self
    controls.allowsPictureInPicturePlayback = !isOff
    if !isOff { preparePlayback() }
  }

  /// The system floats a video only in a session for playback.
  private func preparePlayback() {
    let session = AVAudioSession.sharedInstance()
    guard session.category != .playback, session.category != .playAndRecord else { return }
    try? session.setCategory(.playback, options: .mixWithOthers)
  }

  func request() {
    guard window == nil, !isOpen else { return }
    guard AVPictureInPictureController.isPictureInPictureSupported(),
      let window = AVPictureInPictureController(playerLayer: view.playerLayer)
    else { return report(.pictureerror, "NotSupportedError") }
    guard !isOff, view.player?.currentItem?.status == .readyToPlay else {
      return report(.pictureerror, "InvalidStateError")
    }
    preparePlayback()
    self.window = window
    window.delegate = self
    view.updateVideoLayout()
    // A new controller learns a moment later whether its layer can float.
    possible = window.observe(\.isPictureInPicturePossible, options: [.initial, .new]) {
      [weak self] window, _ in
      guard window.isPictureInPicturePossible else { return }
      DispatchQueue.main.async {
        guard let self, self.window === window, self.possible != nil else { return }
        self.possible = nil
        window.startPictureInPicture()
      }
    }
    DispatchQueue.main.asyncAfter(deadline: .now() + 2) { [weak self, weak window] in
      guard let self, let window, self.window === window, self.possible != nil else { return }
      self.release()
      self.report(.pictureerror, "NotAllowedError")
    }
  }

  private func release() {
    (possible, window) = (nil, nil)
    view.updateVideoLayout()
  }

  /// A window that is still opening closes as soon as it is open.
  func close() {
    if possible != nil { release() }
    guard isOpen, !closing else { return }
    (closing, plays) = (true, view.player?.rate != 0)
    stop()
  }

  private func stop() {
    window?.stopPictureInPicture()
    // AVKit closes its own window only when the video may no longer float.
    controls?.allowsPictureInPicturePlayback = false
  }

  /// Whether the video goes on without its page, which left while the window was open. A video
  /// that the app removes from its page closes its window, as in a browser.
  func outlivesPage() -> Bool {
    guard let visit = shown?.visit, !closing, let entries = host?.snapshot?.entries,
      !entries.contains(where: { $0.visit == visit })
    else {
      close()
      return false
    }
    retired = true
    return true
  }

  private func willOpen() {
    guard !isOpen, let host else { return }
    // The system closes the other window later. The app hears of that first.
    Self.current(host)?.tellLeft()
    let page = sequence(first: view as UIResponder, next: \.next).first { $0 is UIViewController }
    shown = (view, host.controllers.first { $0.value === page }?.key)
    hold(self)
    view.updatePlayback()
  }

  private func opened() {
    open += 1
    if !told { report(.pictureenter, "") }
    told = true
    if closing { stop() }
  }

  private func tellLeft() {
    guard told else { return }
    told = false
    report(.pictureleave, "")
  }

  private func ended(_ controller: AnyObject) {
    if controller === window { release() }
    guard open == 0, let view = shown?.view else { return }
    tellLeft()
    (shown, closing) = (nil, false)
    controls?.allowsPictureInPicturePlayback = !isOff
    if let host, Self.current(host) === self { hold(nil) }
    if retired { return view.stop() }
    if plays { view.player?.play() } else if view.player?.rate == 0 { view.waitsForPlay = true }
    plays = false
    view.updatePlayback()
  }

  private func closed(_ controller: AnyObject) {
    open -= 1
    ended(controller)
  }

  private func failed(_ controller: AnyObject) {
    ended(controller)
    report(.pictureerror, "UnknownError")
  }

  /// The person returns with the button of the window. `closing` is the app's own command.
  private func restore(_ done: (Bool) -> Void) {
    if !closing, let visit = shown?.visit { host?.returnToPage(visit) }
    done(!retired)
  }
}

extension VideoPicture: AVPictureInPictureControllerDelegate {
  func pictureInPictureControllerWillStartPictureInPicture(_: AVPictureInPictureController) {
    willOpen()
  }

  func pictureInPictureControllerDidStartPictureInPicture(_: AVPictureInPictureController) {
    opened()
  }

  func pictureInPictureControllerDidStopPictureInPicture(
    _ controller: AVPictureInPictureController
  ) { closed(controller) }

  func pictureInPictureController(
    _ controller: AVPictureInPictureController, failedToStartPictureInPictureWithError _: Error
  ) { failed(controller) }

  func pictureInPictureController(
    _: AVPictureInPictureController,
    restoreUserInterfaceForPictureInPictureStopWithCompletionHandler done: @escaping (Bool) -> Void
  ) { restore(done) }
}

extension VideoPicture: AVPlayerViewControllerDelegate {
  func playerViewControllerWillStartPictureInPicture(_: AVPlayerViewController) { willOpen() }

  func playerViewControllerDidStartPictureInPicture(_: AVPlayerViewController) { opened() }

  func playerViewControllerDidStopPictureInPicture(_ controller: AVPlayerViewController) {
    closed(controller)
  }

  func playerViewController(
    _ controller: AVPlayerViewController, failedToStartPictureInPictureWithError _: Error
  ) { failed(controller) }

  func playerViewController(
    _: AVPlayerViewController,
    restoreUserInterfaceForPictureInPictureStopWithCompletionHandler done: @escaping (Bool) -> Void
  ) { restore(done) }
}

@MainActor func videoFloats(_ view: SceneVideoView) -> Bool {
  VideoPicture.of(view)?.isOpen == true
}

@MainActor func pictureNeedsLayer(_ view: SceneVideoView) -> Bool {
  VideoPicture.of(view)?.needsLayer == true
}

@MainActor func adoptPicture(_ view: SceneVideoView, _ controls: AVPlayerViewController) {
  VideoPicture.of(view)?.adopt(controls)
}

extension SessionView {
  func readyPicture(_ view: SceneVideoView, _ id: UInt32, _ flags: UInt32) {
    VideoPicture.attach(view, self, off: flags & 256 != 0) { [weak self, weak view] event, name in
      DispatchQueue.main.async {
        guard let self, let view, self.views[id] === view,
          let target = self.snapshot?.nativeTarget(id)
        else { return }
        self.nativeInput(target, event, value: name)
      }
    }
  }

  func keepsPicture(_ view: SceneVideoView) -> Bool {
    VideoPicture.of(view)?.outlivesPage() == true
  }

  func detachPicture(_ view: SceneVideoView) { VideoPicture.detach(view) }

  /// Opens the window of a video, or closes the session's window without an `id`.
  func floatVideo(_ id: UInt32?) {
    guard let id else {
      for case let view as SceneVideoView in views.values { VideoPicture.of(view)?.close() }
      return VideoPicture.current(self)?.close() ?? ()
    }
    guard snapshot?.inert(id) == false, let view = views[id] as? SceneVideoView else { return }
    VideoPicture.of(view)?.request()
  }

  /// Goes back to a page that others of its stack cover.
  fileprivate func returnToPage(_ visit: UInt64) {
    guard let session, let snapshot,
      let page = snapshot.entries.first(where: { $0.visit == visit }),
      let top = snapshot.entries.last(where: {
        $0.outlet == page.outlet && $0.modal_group == page.modal_group && $0.column == page.column
          && $0.presented_stack == page.presented_stack
      }), top.visit != visit
    else { return }
    let header = snapshot.header
    let shown = ExactSceneAcknowledgement(
      session: header.session, revision: header.revision, generation: header.generation)
    if exact_session_traverse(session, shown, page.outlet, top.visit, visit) { runPosted() }
  }
}
