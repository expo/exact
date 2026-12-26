import AppKit
import ExactAppModules
import ExactModules

final class DesktopWindowModule: ExactModule {
  /// Counts the calls that place the window. The newest one wins.
  private var moves = 0
  /// Where a move that still runs takes the window.
  private var goal: CGRect?

  func getWindowBounds(
    context call: CallContext, args: LocalDesktopWindow_GetWindowBoundsArgs
  ) async throws -> WindowBounds {
    let displays = try Displays()
    let frame = try self.context.window(call).frame
    let bounds = displays.flipped(frame)
    let free = displays.flipped(displays.nearest(frame).visibleFrame)
    return WindowBounds(
      screenX: bounds.minX, screenY: bounds.minY, outerWidth: bounds.width,
      outerHeight: bounds.height, availLeft: free.minX, availTop: free.minY,
      availWidth: free.width, availHeight: free.height)
  }

  /// False in full screen, and when a newer call or the person's hand ends the move early.
  func setBounds(
    context call: CallContext, args: LocalDesktopWindow_SetBoundsArgs
  ) async throws -> Bool {
    for (field, value) in [("width", args.width), ("height", args.height)] where value <= 0 {
      throw ModuleCallError.invalidArgument(field: field, detail: "Give a size above 0.")
    }
    let displays = try Displays()
    let window = try self.context.window(call)
    guard !window.styleMask.contains(.fullScreen) else { return false }
    let frame = CGRect(x: args.x, y: args.y, width: args.width, height: args.height)
    return await place(window, at: displays.placed(frame, for: window), animated: args.animate)
  }

  /// Holds the width of the page at `ratio` times its height while a person resizes the window.
  /// 0 lets go. False in full screen, and when the display has no room for the shape.
  func setAspectRatio(
    context call: CallContext, args: LocalDesktopWindow_SetAspectRatioArgs
  ) async throws -> Bool {
    if args.ratio < 0 {
      throw ModuleCallError.invalidArgument(
        field: "ratio", detail: "Give the width divided by the height, or 0 to let go.")
    }
    let window = try self.context.window(call)
    guard !window.styleMask.contains(.fullScreen) else { return false }
    if args.ratio == 0 {
      window.contentResizeIncrements = CGSize(width: 1, height: 1)
      return true
    }
    let frame = goal ?? window.frame
    guard let shaped = try Displays().shaped(frame, of: window, to: args.ratio) else {
      return false
    }
    window.contentAspectRatio = CGSize(width: args.ratio, height: 1)
    // A move to a frame that has the shape goes on.
    return shaped == frame ? true : await place(window, at: shaped, animated: false)
  }

  // Moving never orders the window or activates the app: no press precedes these calls.
  private func place(_ window: NSWindow, at frame: CGRect, animated: Bool) async -> Bool {
    moves += 1
    goal = nil
    let (move, start, begun) = (moves, window.frame, ContinuousClock.now)
    guard animated, window.isVisible, !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    else {
      window.setFrame(frame, display: true)
      return true
    }
    goal = frame
    defer { if move == moves { goal = nil } }
    // AppKit's own animations take no step while the display sleeps, so the call would not answer.
    let time = Duration.seconds(window.animationResizeTime(frame))
    let step = Duration.seconds(1) / (window.screen?.maximumFramesPerSecond ?? 60)
    var last = start
    while true {
      try? await Task.sleep(for: step)
      guard move == moves, window.isVisible, window.frame == last, !window.inLiveResize else {
        return false
      }
      let passed = Task.isCancelled ? 1 : min((ContinuousClock.now - begun) / time, 1)
      let part = passed * passed * (3 - 2 * passed)
      func between(_ from: CGFloat, _ to: CGFloat) -> CGFloat { from + (to - from) * part }
      window.setFrame(
        CGRect(
          x: between(start.minX, frame.minX), y: between(start.minY, frame.minY),
          width: between(start.width, frame.width), height: between(start.height, frame.height)),
        display: true)
      if passed == 1 { return true }
      last = window.frame
    }
  }

  override func destroy() { moves += 1 }
}

/// The displays in AppKit's coordinates, whose origin is the bottom left of the primary display.
@MainActor private struct Displays {
  private let all: [NSScreen]

  init() throws {
    all = NSScreen.screens
    if all.isEmpty { throw ModuleCallError.declaredRefusal(reason: "No display is connected.") }
  }

  /// From AppKit's coordinates to the web's, and back.
  func flipped(_ rect: CGRect) -> CGRect {
    CGRect(
      x: rect.minX, y: all[0].frame.maxY - rect.maxY, width: rect.width, height: rect.height)
  }

  func nearest(_ frame: CGRect) -> NSScreen {
    func shared(_ screen: NSScreen) -> CGFloat {
      let part = screen.visibleFrame.intersection(frame)
      return part.isNull ? 0 : part.width * part.height
    }
    func distance(_ screen: NSScreen) -> CGFloat {
      hypot(screen.frame.midX - frame.midX, screen.frame.midY - frame.midY)
    }
    return all.min {
      let (left, right) = (shared($0), shared($1))
      return left == right ? distance($0) < distance($1) : left > right
    }!
  }

  /// `frame` with its page in `ratio`, as wide as it was if the display has room for that.
  func shaped(_ frame: CGRect, of window: NSWindow, to ratio: CGFloat) -> CGRect? {
    let page = window.contentRect(forFrameRect: frame).size
    let around = CGSize(width: frame.width - page.width, height: frame.height - page.height)
    let free = nearest(frame).visibleFrame
    let least = max(
      window.minSize.width - around.width, (window.minSize.height - around.height) * ratio)
    let most = min(free.width - around.width, (free.height - around.height) * ratio)
    guard least <= most else { return nil }
    let width = max(least, min(page.width, most)).rounded()
    let size = CGSize(
      width: width + around.width, height: (width / ratio).rounded() + around.height)
    return placed(CGRect(origin: flipped(frame).origin, size: size), for: window)
  }

  /// The frame that a page asks for, moved so far that a person can still reach the title bar.
  /// A page can ask for any number, and nobody has to press anything first.
  func placed(_ asked: CGRect, for window: NSWindow) -> CGRect {
    let whole = all.reduce(CGRect.null) { $0.union($1.frame) }
    func limit(_ value: CGFloat, _ low: CGFloat, _ high: CGFloat) -> CGFloat {
      max(low, min(value, high))
    }
    let size = CGSize(
      width: limit(asked.width, window.minSize.width, whole.width),
      height: limit(asked.height, window.minSize.height, whole.height))
    let origin = CGPoint(x: limit(asked.minX, -1e6, 1e6), y: limit(asked.minY, -1e6, 1e6))
    var frame = flipped(CGRect(origin: origin, size: size))

    let title = window.frame.height - window.contentLayoutRect.height
    let titled = window.styleMask.contains(.titled) && title > 0
    // The window's buttons take the first 70 points or so of a title bar.
    let grip = CGSize(width: min(titled ? 120 : 40, size.width), height: titled ? title : 40)
    let reachable = all.contains {
      let free = $0.visibleFrame
      let across = min(free.maxX, frame.maxX) - max(free.minX, frame.minX)
      return across >= grip.width && frame.maxY <= free.maxY
        && frame.maxY - grip.height >= free.minY
    }
    if reachable { return frame }
    let free = nearest(frame).visibleFrame
    frame.origin.x = limit(
      frame.minX, free.minX + grip.width - size.width, free.maxX - grip.width)
    frame.origin.y =
      limit(frame.maxY, free.minY + grip.height, free.maxY) - size.height
    return frame
  }
}
