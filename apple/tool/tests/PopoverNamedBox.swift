@MainActor func checkNamedBox(
  _ window: UIWindow, _ host: SessionView, _ button: UIButton, _ dialogs: DialogHost,
  _ frames: inout [String], _ check: (Bool, String) -> Void,
  _ require: (String, @MainActor () -> Bool) async -> Bool
) async {
  let name: UInt32 = 60
  let anchored = ExactSceneDialogPart(node: 2, owner: name, part: 5)
  let near = CGRect(x: 200, y: 300, width: 400, height: 40)
  let below = CGRect(x: 240, y: 420, width: 400, height: 40)
  host.snapshot?.sizes[2] = (200, 120)
  host.snapshot?.dialogs[2]?.side = 2
  host.snapshot?.dialogs[2]?.has_detents = 0
  window.frame = window.windowScene!.coordinateSpace.bounds
  host.layoutIfNeeded()
  button.frame = CGRect(x: 540, y: 305, width: 40, height: 30)

  func stands(_ label: String, _ panel: UIViewController, under box: CGRect) async -> Bool {
    func place() -> CGRect { panel.view.convert(panel.view.bounds, to: host) }
    let ready = await require(label) {
      panel.view.window === window && abs(place().midX - box.midX) < 1
        && (0...30).contains(place().minY - box.maxY)
    }
    frames.append("\(label): panel \(place()) box \(box)")
    return ready
  }
  func open(_ label: String, under box: CGRect) async -> UIViewController? {
    dialogs.refresh(replaced: [2], animated: false)
    dialogs.show(2, invoker: 50, animated: false)
    guard let panel = dialogs.controllers[2],
      await stands("\(label) opened at", panel, under: box)
    else { return nil }
    return panel
  }
  func close(_ panel: UIViewController) async -> Bool {
    dialogs.close(2)
    return await require("closed") { panel.presentingViewController == nil && !dialogs.moving }
  }

  host.snapshot?.parts[2] = anchored
  host.boxes[name] = near
  guard let panel = await open("box", under: near) else { return }
  host.boxes[name] = below
  dialogs.refresh(replaced: [], animated: false)
  guard await stands("revision", panel, under: below) else { return }
  let field = UIView(frame: near)
  host.addSubview(field)
  host.views[name] = field
  dialogs.refresh(replaced: [], animated: false)
  guard await stands("view", panel, under: near) else { return }
  field.frame = below
  guard await stands("watched", panel, under: below) else { return }
  host.snapshot?.parts[2] = nil
  dialogs.refresh(replaced: [], animated: false)
  guard await stands("box gone", panel, under: button.frame) else { return }
  host.snapshot?.parts[2] = anchored
  dialogs.refresh(replaced: [], animated: false)
  button.frame.origin.x -= 60
  guard await stands("box back", panel, under: button.frame), await close(panel) else { return }

  guard let closing = await open("view", under: below) else { return }
  let source = closing.popoverPresentationController?.sourceRect
  host.snapshot?.parts[2] = nil
  dialogs.refresh(replaced: [], animated: false)
  dialogs.close(2)
  let still = closing.popoverPresentationController?.sourceRect == source
  check(still, "the closing panel left its box")
  guard await require("closed", { closing.presentingViewController == nil && !dialogs.moving })
  else { return }

  host.snapshot?.parts[2] = anchored
  field.frame.origin.y = -200
  guard let hidden = await open("hidden box", under: button.frame), await close(hidden)
  else { return }

  field.frame = near
  for invoker in [nil, 50] as [UInt32?] {
    host.snapshot?.parts[2] = anchored
    button.frame.origin.y = 305
    dialogs.show(2, invoker: invoker, animated: false)
    guard let alone = dialogs.controllers[2], await stands("no button", alone, under: near)
    else { return }
    button.frame.origin.y = -200
    host.snapshot?.parts[2] = nil
    dialogs.refresh(replaced: [], animated: false)
    let centred = await require("centred") {
      let place = alone.view.convert(alone.view.bounds, to: host)
      frames.append("centred: \(place) in \(host.bounds)")
      return abs(place.midX - host.bounds.midX) < 1 && abs(place.midY - host.bounds.midY) < 40
    }
    guard centred, await close(alone) else { return }
  }

  host.snapshot?.parts[2] = nil
  let page = UIImageView(frame: CGRect(x: 160, y: 210, width: 600, height: 400))
  host.addSubview(page)
  host.views[name] = page
  let pageTarget = host.snapshot!.nativeTarget(name)!.target
  let word = CGRect(x: 20, y: 32, width: 64, height: 18)
  for invalid in [
    CGRect.zero, word.offsetBy(dx: 600, dy: 0), CGRect(x: CGFloat.nan, y: 0, width: 1, height: 1),
  ] {
    dialogs.show(2, animated: false, fromRect: RectOpener(pageTarget, invalid))
    check(!dialogs.stands(2), "opened invalid sourceRect")
  }
  let box = [20.0, 32, 64, 18].withUnsafeBufferPointer { DialogHost.DialogRect($0.baseAddress)! }
  dialogs.show(2, animated: false, fromRect: rectOpener(pageTarget, box))
  guard let editor = dialogs.controllers[2], let pop = editor.popoverPresentationController,
    await require("word panel", { editor.view.window === window && !dialogs.moving })
  else { return }
  func checkWord(_ rect: CGRect, _ label: String) {
    let actual = pop.sourceView?.convert(pop.sourceRect, to: window)
    let expected = page.convert(rect, to: window)
    frames.append("\(label) \(String(describing: actual)) expected \(expected)")
    check(pop.sourceItem == nil && actual == expected, label)
  }
  checkWord(word, "word bounds")
  page.frame.origin.x += 48
  checkWord(word, "resized sidebar")
  let saved = pop.sourceRect
  page.frame.origin.x = -100
  check(pop.sourceRect == saved, "hidden word moved")
  page.frame.origin.x = -52
  checkWord(CGRect(x: 52, y: 32, width: 32, height: 18), "clipped word")
  page.frame.origin.x = 160
  let note = UITextField(frame: editor.view.bounds)
  editor.view.addSubview(note)
  note.text = "draft"
  check(note.becomeFirstResponder(), "focus")
  let closes = host.closes
  let next = word.offsetBy(dx: 100, dy: 0)
  dialogs.show(2, animated: false, fromRect: RectOpener(pageTarget, next))
  checkWord(next, "next word")
  check(host.closes == closes, "closed on retarget")
  check(
    editor === dialogs.controllers[2] && note.text == "draft" && note.isFirstResponder, "lost draft"
  )
  host.boxes[name] = nil
  host.views[name] = nil
  dialogs.refresh(replaced: [], animated: false)
  guard
    await require("source retired", { editor.presentingViewController == nil && !dialogs.moving })
  else { return }

  host.views[name] = page
  host.snapshot?.painted = 2
  host.snapshot?.dialogs[2]?.closedby = 0
  dialogs.refresh(replaced: [2], animated: false)
  dialogs.show(2, animated: false, fromRect: RectOpener(pageTarget, word))
  check(!dialogs.stands(2), "a banner cannot point at a rectangle")
  dialogs.show(2, animated: false)
  check(dialogs.stands(2), "plain painted banner refused")
  dialogs.close(2)
  host.snapshot?.painted = nil
  dialogs.refresh(replaced: [2], animated: false)

  host.views[name] = nil
  host.boxes[name] = near
  dialogs.show(2, animated: false, fromRect: RectOpener(pageTarget, word))
  func placed(_ frame: CGRect) -> Bool {
    let pop = dialogs.controllers[2]?.popoverPresentationController
    let rect = word.intersection(CGRect(origin: .zero, size: frame.size))
    return dialogs.stands(2)
      && pop?.sourceRect == host.convert(rect.offsetBy(dx: frame.minX, dy: frame.minY), to: window)
  }
  guard await require("layout-only source", { placed(near) && !dialogs.moving }) else { return }
  host.boxes[name] = below
  dialogs.refresh(replaced: [], animated: false)
  check(placed(below), "layout-only revision")
  guard let panel = dialogs.controllers[2], await close(panel) else { return }
  host.views[name] = page
  dialogs.show(2, animated: false, fromRect: RectOpener(pageTarget, word))
  guard await require("before inert", { dialogs.stands(2) && !dialogs.moving }) else { return }
  host.snapshot?.inertSource = name
  dialogs.refresh(replaced: [], animated: false)
  _ = await require("inert source retired") { !dialogs.stands(2) && !dialogs.moving }
}
