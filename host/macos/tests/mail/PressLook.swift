import Metal
import ObjectiveC.runtime

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView, macCoreOffMain == expectsWorker
    else { fatalError("missing window or wrong owner") }
    let recorder = PressRecorder.install()
    window.alphaValue = 0
    window.appearance = NSAppearance(named: .aqua)
    window.makeKeyAndOrderFront(nil)
    let calm = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion

    func find(_ name: String) -> NSView? {
      host.testIds.first { $0.value == name }.flatMap { host.views[$0.key] }
    }
    func until(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(8)
      while !ready() {
        if Date() > deadline { fatalError("waiting for \(label)") }
        RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.05))
      }
    }
    func view(_ name: String) -> NSView {
      until(name) { find(name)?.window != nil }
      return find(name)!
    }
    func count() -> String {
      host.testIds.first { $0.value == "count" }.flatMap { host.snapshot?.text($0.key) } ?? ""
    }
    func send(_ kind: NSEvent.EventType, _ target: NSView) {
      let window = target.window!
      if !window.isKeyWindow { window.becomeKey() }
      let middle = NSPoint(x: target.bounds.midX, y: target.bounds.midY)
      let event = NSEvent.mouseEvent(
        with: kind, location: target.convert(middle, to: nil), modifierFlags: [],
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
        context: nil, eventNumber: 1, clickCount: 1, pressure: kind == .leftMouseDown ? 1 : 0)!
      NSApp.postEvent(event, atStart: false)
      if let next = NSApp.nextEvent(
        matching: NSEvent.EventTypeMask(rawValue: 1 << kind.rawValue), until: .distantPast,
        inMode: .eventTracking, dequeue: true)
      {
        NSApp.sendEvent(next)
      }
    }
    func running(_ view: NSView, _ part: String) -> CABasicAnimation? {
      let layer =
        part == "background" ? (view as? SceneBoxView)?.fillLayer ?? view.layer : view.layer
      return layer?.animation(forKey: "exact.press.\(part)") as? CABasicAnimation
    }
    /// The value a held control keeps on screen, over a model that stays at rest.
    func held(_ view: NSView, _ part: String) -> Any? {
      running(view, part).flatMap { $0.isRemovedOnCompletion ? nil : $0.toValue }
    }
    /// The opacity that a held control shows.
    func faded(_ view: NSView) -> CGFloat? {
      (held(view, "opacity") as? CGFloat).map { $0 + view.alphaValue }
    }
    /// What the window server draws of a view beside `control`. `presentation()` applies additive
    /// transforms in another order.
    func drawn(_ view: NSView, _ control: NSView, animation: CAAnimation? = nil) -> CGRect {
      let side = 640
      let descriptor = MTLTextureDescriptor.texture2DDescriptor(
        pixelFormat: .bgra8Unorm, width: side, height: side, mipmapped: false)
      descriptor.usage = [.renderTarget, .shaderRead]
      let source = view.layer!
      let origin = control.layer!.position
      guard let texture = MTLCreateSystemDefaultDevice()?.makeTexture(descriptor: descriptor),
        let queue = texture.device.makeCommandQueue()
      else { fatalError("missing offscreen render target") }
      let renderer = CARenderer(
        mtlTexture: texture, options: [kCARendererMetalCommandQueue: queue])
      let (root, box) = (CALayer(), CALayer())
      root.frame = CGRect(x: 0, y: 0, width: side, height: side)
      root.backgroundColor = NSColor.black.cgColor
      (root.speed, root.timeOffset) = (0, 9)
      (box.bounds, box.anchorPoint, box.transform) =
        (source.bounds, source.anchorPoint, source.transform)
      box.position = CGPoint(
        x: 320 + source.position.x - origin.x, y: 320 + source.position.y - origin.y)
      box.backgroundColor = NSColor.white.cgColor
      if let copy = animation?.copy() as? CAAnimation {
        copy.beginTime = 1
        box.add(copy, forKey: nil)
      }
      root.addSublayer(box)
      (renderer.layer, renderer.bounds) = (root, root.bounds)
      for _ in 0..<3 {
        CATransaction.flush()
        renderer.beginFrame(atTime: CACurrentMediaTime(), timeStamp: nil)
        renderer.addUpdate(root.bounds)
        renderer.render()
        renderer.endFrame()
      }
      let fence = queue.makeCommandBuffer()!
      fence.commit()
      fence.waitUntilCompleted()
      var pixels = [UInt8](repeating: 0, count: side * side * 4)
      texture.getBytes(
        &pixels, bytesPerRow: side * 4, from: MTLRegionMake2D(0, 0, side, side), mipmapLevel: 0)
      var ink = CGRect.null
      for i in 0..<(side * side) where pixels[i * 4] > 127 {
        ink = ink.union(CGRect(x: i % side, y: i / side, width: 1, height: 1))
      }
      return ink
    }
    /// The shadow scales around the centre of the control, even when the control is rotated.
    func scales(_ view: NSView, _ control: NSView, to factor: CGFloat, hover: Bool = false) -> Bool
    {
      let animation =
        hover ? view.layer?.animation(forKey: "exact.hover.transform") : running(view, "transform")
      let (rest, now) = (drawn(view, control), drawn(view, control, animation: animation))
      let whole = view === control ? rest : drawn(control, control)
      if hover && view === control {
        let size = control.bounds.size
        let full =
          control.frameRotation == 0 ? size : CGSize(width: size.height, height: size.width)
        guard abs(now.width - full.width) <= 1, abs(now.height - full.height) <= 1 else {
          fputs("Hover drew \(now.size), expected \(full)\n", stderr)
          return false
        }
      }
      let want = CGRect(
        x: whole.midX + (rest.minX - whole.midX) * factor,
        y: whole.midY + (rest.minY - whole.midY) * factor,
        width: rest.width * factor, height: rest.height * factor)
      let fits =
        abs(now.minX - want.minX) <= 1 && abs(now.minY - want.minY) <= 1
        && abs(now.maxX - want.maxX) <= 1 && abs(now.maxY - want.maxY) <= 1
      if !fits { fputs("\(view) is drawn at \(now), not \(want)\n", stderr) }
      return fits
    }
    func near(_ a: CGFloat?, _ b: CGFloat) -> Bool { a.map { abs($0 - b) < 0.001 } ?? false }

    // Every part of the look is held, and the shadow beside the control follows it.
    let card = view("card")
    let id = (card as! SceneBoxView).nodeId
    let shadows = appOuterShadowCarriers(host, id)
    guard !shadows.isEmpty else { fatalError("the card has no shadow beside it") }
    let size = card.frame
    func hoverColour() -> CGColor? {
      let fill = (card as! SceneBoxView).fillLayer ?? card.layer!
      let animation = fill.animation(forKey: "exact.hover.backgroundColor") as? CABasicAnimation
      return animation.map { $0.toValue as! CGColor }
    }
    var failures = [String]()
    let label = view("count") as! SceneIdentifiedView
    if label.pad == nil { failures.append("missing leaf pad") }
    let box = view("round") as! SceneBoxView
    box.displayIfNeeded()
    host.updateHover(box)
    let flat = box.paint
    box.paint = (card as! SceneBoxView).paint
    box.updateLayer()
    let key = "exact.hover.backgroundColor"
    if box.fillLayer?.animation(forKey: key) == nil || box.layer?.animation(forKey: key) != nil {
      failures.append("hover did not follow fill")
    }
    box.paint = flat
    box.updateLayer()
    if box.layer?.animation(forKey: key) == nil { failures.append("hover lost on flatten") }
    func hoverValue(_ part: String) -> Any? {
      (card.layer?.animation(forKey: "exact.hover." + part) as? CABasicAnimation)?.toValue
    }
    let half = view("half") as! SceneBoxView
    host.updateHover(half)
    if !scales(half, half, to: 2, hover: true) { failures.append("half size") }
    if half.layer?.animation(forKey: key) != nil { failures.append("role cleared the fill") }
    if #available(macOS 26, *) {
      let edges = view("edges") as! SceneBoxView
      edges.displayIfNeeded()
      host.updateHover(edges)
      if edges.paintSurface === edges || edges.paintSurface.layer?.animation(forKey: key) == nil
        || edges.layer?.animation(forKey: key) != nil
      {
        failures.append("extended background")
      }
    }
    func checkPose() {
      for part in [card] + shadows where !scales(part, card, to: 2, hover: true) {
        failures.append("hover scale on \(part)")
      }
      if !near(hoverValue("opacity") as? CGFloat, 0.45) { failures.append("hover opacity") }
    }
    func tab(to target: NSView, back: Bool = false) {
      let window = target.window!
      let key = back ? "\u{19}" : "\t"
      window.sendEvent(
        NSEvent.keyEvent(
          with: .keyDown, location: .zero, modifierFlags: back ? .shift : [],
          timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
          context: nil, characters: key, charactersIgnoringModifiers: key, isARepeat: false,
          keyCode: 48)!)
      until("Tab to \(target)") { window.firstResponder === target }
    }
    host.updateHover(nil)
    if !window.isKeyWindow { window.becomeKey() }
    precondition(window.makeFirstResponder(host))
    tab(to: card)
    let yellow = packedCGColor(0xfacc_15ff)
    guard hoverColour() == yellow else { fatalError("Tab did not draw the focus background") }
    for part in [card] + shadows {
      precondition(scales(part, card, to: 2, hover: true))
    }
    window.appearance = NSAppearance(named: .darkAqua)
    guard hoverColour() == packedCGColor(0x854d_0eff) else { fatalError("dark focus") }
    window.appearance = NSAppearance(named: .aqua)
    host.updateHover(card)
    guard hoverColour() == yellow else { fatalError("hover hid keyboard focus") }
    checkPose()
    let tile = view("tile") as! SceneBoxView
    precondition(!(tile is SceneControlView))
    tab(to: tile)
    let fade = "exact.hover.opacity"
    func fadedByFocus(_ target: NSView, _ opacity: CGFloat) -> Bool {
      let animation = target.layer?.animation(forKey: fade) as? CABasicAnimation
      return near(animation?.toValue as? CGFloat, opacity)
    }
    if !fadedByFocus(tile, 0.5) { failures.append("no focus on the tile") }
    tab(to: view("kept"))
    if tile.layer?.animation(forKey: fade) != nil { failures.append("tile kept focus") }
    tab(to: tile, back: true)
    if !fadedByFocus(tile, 0.5) { failures.append("no focus on the tile going back") }
    guard hoverColour() == packedCGColor(0x9ac6_ffff) else { fatalError("lost hover on blur") }
    host.updateHover(nil)
    window.resignKey()
    if tile.layer?.animation(forKey: fade) != nil {
      failures.append("inactive window kept focus paint")
    }
    window.becomeKey()
    if !fadedByFocus(tile, 0.5) { failures.append("key window lost focus paint") }
    send(.otherMouseDown, tile)
    send(.otherMouseUp, tile)
    if tile.layer?.animation(forKey: fade) != nil {
      failures.append("middle click kept focus paint")
    }
    tab(to: card, back: true)
    guard hoverColour() == yellow else { fatalError("missing focus on Shift-Tab") }
    card.isHidden = true
    refreshHoverLook(host)
    if hoverColour() != nil { failures.append("the hidden card still draws its focus colour") }
    // AppKit can accept the keyboard target after its view has been hidden.
    precondition(window.makeFirstResponder(card))
    macKeyboardLook(host, card)
    card.isHidden = false
    refreshHoverLook(host)
    if hoverColour() != nil { failures.append("hidden card kept focus paint") }
    precondition(window.makeFirstResponder(host))
    tab(to: card)
    precondition(hoverColour() == yellow)
    // AppKit can keep the same responder while the control is disabled.
    let toggle = (view("toggle") as! SceneBoxView).nodeId
    for disabled in [true, false] {
      precondition(host.performAccessiblePress(toggle))
      until("card availability") { (card as! SceneBoxView).isDisabled == disabled }
      guard hoverColour() == nil else {
        fatalError("the card kept its keyboard look after disabling")
      }
    }
    precondition(window.makeFirstResponder(host))
    guard hoverColour() == nil else { fatalError("focus survived blur") }
    tab(to: card)
    host.updateHover(card)
    checkPose()
    guard hoverColour() == yellow else { fatalError("missing focus before press") }
    send(.leftMouseDown, card)
    guard !hasKeyboardLook(card) else { fatalError("mouse down kept the keyboard look") }
    if hoverValue("transform") != nil || hoverValue("opacity") != nil {
      failures.append("hover hid press pose")
    }
    let control = card as! SceneControlView
    control.isDisabled = true
    refreshHoverLook(host)
    if hoverColour() == nil { failures.append("disabled press suppressed hover") }
    control.isDisabled = false
    refreshHoverLook(host)
    guard hoverColour() == nil else {
      fatalError(
        "hover hid press, held \(String(describing: held(card, "background"))), path \(host.hoverPath.map { $0.node })"
      )
    }
    for part in [card] + shadows {
      guard scales(part, card, to: 0.8) else { fatalError("a part of the card is out of place") }
      guard near(faded(part), 0.6), near(part.alphaValue, 0.8) else {
        fatalError("\(part) fades to \(String(describing: faded(part)))")
      }
    }
    guard let red = held(card, "background"),
      CFEqual(red as AnyObject, packedCGColor(0xff00_00ff)), card.frame == size
    else { fatalError("held background \(String(describing: held(card, "background")))") }
    guard near(running(card, "transform").map { CGFloat($0.duration) }, 0.12) else {
      fatalError("wrong duration")
    }
    send(.leftMouseUp, card)
    for part in ["transform", "opacity", "background"] {
      guard held(card, part) == nil, calm == (running(card, part) == nil) else {
        fatalError("\(part) after the release: \(String(describing: running(card, part)))")
      }
    }
    checkPose()

    guard hoverColour() != nil else { fatalError("release lost hover") }
    host.updateHover(nil)
    guard hoverColour() == nil else { fatalError("leave kept hover") }
    until("one press") { count() == "1 0" }

    // A revision while the button is down keeps the look and fits it to the new box.
    let kept = view("kept")
    let width = kept.frame.width
    send(.leftMouseDown, kept)
    until("the wider button") { kept.frame.width == width + 20 }
    guard scales(kept, kept, to: 0.9), near(faded(kept), 0.25)
    else { fatalError("the revision changed the look") }
    send(.leftMouseUp, kept)
    guard held(kept, "transform") == nil, held(kept, "opacity") == nil
    else { fatalError("the look stays after the release") }

    // A revision during the press gives the box a fill layer of its own.
    let round = view("round")
    send(.leftMouseDown, round)
    guard held(round, "background") != nil else { fatalError("the round button is not held") }
    until("a fill of its own") {
      round.displayIfNeeded()
      return (round as! SceneBoxView).fillLayer != nil
    }
    send(.leftMouseUp, round)
    guard round.layer?.animation(forKey: "exact.press.background") == nil
    else { fatalError("the box below the fill keeps the look") }

    // Another window takes the keyboard while the button is down.
    send(.leftMouseDown, card)
    guard held(card, "transform") != nil else { fatalError("the card is not held again") }
    window.resignKey()
    guard held(card, "transform") == nil
    else { fatalError("the look stays in a window that lost the keyboard") }
    send(.leftMouseUp, card)

    // Dark mode can begin during a press, and a route can cover the control.
    send(.leftMouseDown, card)
    window.appearance = NSAppearance(named: .darkAqua)
    guard let green = held(card, "background"),
      CFEqual(green as AnyObject, packedCGColor(0x00ff_00ff))
    else { fatalError("dark \(String(describing: held(card, "background")))") }
    window.appearance = NSAppearance(named: .aqua)
    // A revision can start a transition of the scale during a press. The press stays above it.
    let later = CABasicAnimation(keyPath: "transform.scale.x")
    later.duration = 9
    later.beginTime = card.layer!.convertTime(CACurrentMediaTime(), from: nil)
    card.layer?.add(later, forKey: "later")
    host.press.refresh(host)
    for (part, layer) in [
      ("transform", card.layer!), ("background", (card as! SceneBoxView).fillLayer ?? card.layer!),
    ] {
      let press = layer.animation(forKey: "exact.press.\(part)")!
      guard press.beginTime >= later.beginTime
      else { fatalError("the \(part) of the press is below a later animation") }
    }
    card.layer?.removeAnimation(forKey: "later")
    card.isHidden = true
    host.press.refresh(host)
    guard running(card, "transform") == nil, running(card, "background") == nil
    else { fatalError("a hidden button keeps its look") }
    card.isHidden = false
    send(.leftMouseUp, card)

    // An animation goes on below the press. The clock of the window stands still from here to the
    // end of this part.
    let pulse = view("pulse")
    var root = pulse.layer!
    while let parent = root.superlayer { root = parent }
    func at(_ time: Double) -> (scale: CGFloat, opacity: CGFloat) {
      root.timeOffset = time
      CATransaction.flush()
      let live = pulse.layer!.presentation()!
      return (live.affineTransform().a, CGFloat(live.opacity))
    }
    if !calm {
      until("the pulse") {
        pulse.layer?.animationKeys()?.contains { $0.hasPrefix("exact.keyframe") } == true
      }
      let start = root.convertTime(CACurrentMediaTime(), from: nil)
      root.speed = 0
      func same(
        _ label: String, _ time: Double, scale: CGFloat = 1, less: CGFloat = 0,
        _ alone: (scale: CGFloat, opacity: CGFloat)
      ) {
        let shown = at(time)
        guard abs(shown.scale - alone.scale * scale) < 0.01,
          abs(shown.opacity - alone.opacity + less) < 0.01
        else { fatalError("\(label): \(shown), without a press \(alone)") }
      }
      let alone = [0, 0.05, 1, 1.05, 2].map { at(start + $0) }
      guard alone[4].scale > alone[0].scale + 0.3 else { fatalError("no pulse \(alone)") }
      _ = at(start)
      send(.leftMouseDown, pulse)
      same("pressed", start, alone[0])
      // A revision on the way does not start the look again.
      let part = at(start + 0.05)
      host.press.refresh(host)
      same("a revision", start + 0.05, part)
      same("held", start + 1, scale: 0.5, less: 0.3, alone[2])
      send(.leftMouseUp, pulse)
      same("released", start + 1, scale: 0.5, less: 0.3, alone[2])
      let half = at(start + 1.05)
      guard half.scale > alone[3].scale * 0.6, half.scale < alone[3].scale * 0.9
      else { fatalError("on the way back \(half)") }
      // A second press starts from what is on the screen.
      send(.leftMouseDown, pulse)
      let again = at(start + 1.05)
      guard abs(again.scale - half.scale) < 0.01, abs(again.opacity - half.opacity) < 0.01
      else { fatalError("the second press jumps from \(half) to \(again)") }
      send(.leftMouseUp, pulse)
      same("at rest", start + 2, alone[4])
      (root.speed, root.timeOffset) = (1, 0)
      CATransaction.flush()
    }

    // A control that becomes disabled or goes away lets go of its look.
    let lock = view("lock")
    send(.leftMouseDown, lock)
    until("the disabled button") { (lock as! SceneControlView).isDisabled }
    guard running(lock, "transform") == nil else { fatalError("a disabled button looks pressed") }
    send(.leftMouseUp, lock)
    let gone = view("drop")
    send(.leftMouseDown, gone)
    let next = view("next")
    guard running(gone, "transform") == nil, running(next, "transform") == nil
    else { fatalError("a removed button leaves its look behind") }
    send(.leftMouseUp, next)

    let dialogs = MacDialogHost(background: false)
    dialogs.host = host
    host.dialogHostStorage = dialogs
    precondition(host.performAccessiblePress((view("panelButton") as! SceneBoxView).nodeId))
    until("popover") {
      guard let panel = find("start")?.window else { return false }
      return panel !== window && panel === macInputWindow(host)
    }
    let start = view("start")
    let end = view("end")
    let panel = start.window!
    let dialog = dialogs.stack.last!.node
    precondition(panel.makeFirstResponder(start))
    tab(to: end)
    if !fadedByFocus(end, 0.7) { failures.append("popover Tab") }
    tab(to: start, back: true)
    if !fadedByFocus(start, 0.6) { failures.append("popover Shift-Tab") }
    // Tab back in the document while the manual popover is still open.
    precondition(window.makeFirstResponder(card))
    tab(to: tile)
    precondition(fadedByFocus(tile, 0.5) && macInputWindow(host) === panel)
    let tileID = tile.nodeId
    for inert in [true, false] {
      precondition(host.performAccessiblePress(toggle))
      until("tile availability") { host.snapshot?.inert(tileID) == inert }
      if tile.layer?.animation(forKey: fade) != nil {
        failures.append("tile kept focus paint beside a popover, inert=\(inert)")
      }
    }
    let row = view("row")
    precondition(window.makeFirstResponder(next))
    tab(to: row)
    guard fadedByFocus(row, 0.35), macInputWindow(host) === panel else {
      fatalError("missing document focus beside a popover")
    }
    let words = view("words")
    send(.leftMouseDown, words)
    send(.leftMouseUp, words)
    if window.firstResponder !== row || row.layer?.animation(forKey: fade) != nil {
      failures.append("a click on the focused row kept its keyboard look")
    }
    precondition(host.performAccessiblePress((view("done") as! SceneBoxView).nodeId))
    until("closed popover") { macInputWindow(host) === window }

    // A sheet can keep a different first responder from its document.
    precondition(window.makeFirstResponder(tile))
    tab(to: card, back: true)
    precondition(hoverColour() == yellow)
    dialogs.showDialog(dialog, invoker: nil, modal: true)
    until("sheet") { window.attachedSheet != nil }
    window.appearance = NSAppearance(named: .darkAqua)
    if hoverColour() == yellow { failures.append("stale focus colour behind a sheet") }
    window.appearance = NSAppearance(named: .aqua)
    dialogs.dismissDialog(dialog, notifyClose: true)
    until("closed sheet") { window.attachedSheet == nil }

    // The innermost control decides about a cue, when the button goes down.
    func cues(_ name: String, _ expected: [NSHapticFeedbackManager.FeedbackPattern]) {
      recorder.patterns = []
      let target = view(name)
      send(.leftMouseDown, target)
      let down = recorder.patterns
      send(.leftMouseUp, target)
      guard down == expected, recorder.patterns == expected
      else { fatalError("\(name) played \(down), then \(recorder.patterns)") }
    }
    cues("card", [])
    cues("tick", [.alignment])
    cues("never", [])
    cues("words", [.generic])
    cues("plain", [])
    cues("name", [.alignment])
    // A press in the window of another session is not one here.
    let other = NSWindow(
      contentRect: window.frame, styleMask: .titled, backing: .buffered, defer: false)
    other.isReleasedWhenClosed = false
    other.alphaValue = 0
    let twin = SceneControlView(nodeId: (view("tick") as! SceneBoxView).nodeId)
    twin.frame = NSRect(x: 0, y: 0, width: 100, height: 30)
    other.contentView?.addSubview(twin)
    other.orderFront(nil)
    recorder.patterns = []
    send(.leftMouseDown, twin)
    send(.leftMouseUp, twin)
    guard recorder.patterns.isEmpty else { fatalError("a press in another window plays a cue") }
    other.close()

    send(.leftMouseDown, view("cheer"))
    guard recorder.patterns.isEmpty else { fatalError("the action ran before the release") }
    send(.leftMouseUp, view("cheer"))
    until("the cues of the action") { recorder.patterns.count == 3 }
    guard recorder.patterns == [.alignment, .levelChange, .generic]
    else { fatalError("the action played \(recorder.patterns)") }

    // A row that scrolls away gives its view to another row.
    let reused = card as! SceneControlView
    host.updateHover(half)
    half.resetForRecycle(newId: half.nodeId)
    if half.layer?.animation(forKey: "exact.hover.transform") != nil {
      failures.append("recycled flat box")
    }
    host.updateHover(card)
    guard hoverColour() != nil else { fatalError("missing hover before recycle") }
    let oldFill = reused.fillLayer
    reused.resetForRecycle(newId: id)
    for layer in [oldFill, reused.layer, reused.paintSurface.layer] + shadows.map({ $0.layer }) {
      if layer?.animationKeys()?.contains(where: { $0.hasPrefix("exact.hover.") }) == true {
        failures.append("recycled hover")
      }
    }
    host.updateHover(nil)
    if !failures.isEmpty { fatalError(failures.joined(separator: ", ")) }
    reused.setPressed(true)
    guard held(card, "transform") != nil else { fatalError("the card is not held") }
    reused.resetForRecycle(newId: id)
    host.press.refresh(host)
    guard running(card, "transform") == nil, running(card, "background") == nil
    else { fatalError("a reused view keeps a look") }
  }
}
