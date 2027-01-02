import UIKit

private final class PhotoTouch: UITouch {
  weak var photo: UIView?
  var point = CGPoint.zero
  var time = 0.0
  override var view: UIView? { photo }
  override var timestamp: TimeInterval { time }
  override func location(in view: UIView?) -> CGPoint { view?.convert(point, from: nil) ?? point }
}

@MainActor final class GestureTimingChecks {
  init(_ host: SessionView) {
    DispatchQueue.main.async { self.exercise(host) }
  }

  private func exercise(_ host: SessionView) {
    func view(_ name: String) -> UIView {
      host.views.values.first { $0.accessibilityIdentifier == name }!
    }
    let photo = view("photo")
    let card = view("card")
    let button = view("move") as! UIControl
    func move(to target: Float, then sample: @escaping () -> Void) {
      button.sendActions(for: .touchUpInside)
      func afterRevision() {
        let row: ExactSceneTransform? = host.snapshot?.row(UInt32(photo.tag), .transform)
        if row?.tx == target {
          sample()
        } else {
          DispatchQueue.main.asyncAfter(deadline: .now() + 0.01, execute: afterRevision)
        }
      }
      DispatchQueue.main.async(execute: afterRevision)
    }

    // A layer animation can hide a correct gesture sample until the animation ends.
    func competing() -> Bool {
      photo.layer.animation(forKey: "exact.transform.translation.x") != nil
    }
    func poses() -> [[CGFloat]] {
      ["pan", "grid"].map { name in
        let box = view(name)
        let t = box.transform
        return [t.tx, t.ty, t.a, box.alpha]
      }
    }
    let styled = poses()
    let mounted = photo.transform.tx
    let onMount = competing()
    move(to: 150) {
      let immediate = card.transform.tx
      let onEdit = competing()
      let fading = photo.layer.animation(forKey: "exact.opacity") != nil
      GestureSessionHost.forHost(host).display(at: CACurrentMediaTime() + 5)
      let midpoint = photo.transform.tx
      let unstyled = poses()
      move(to: 50) {
        let swipe = self.replaceSwipe(view("swipe"), in: host)
        let session = GestureSessionHost.forHost(host)
        var time = CACurrentMediaTime() + 30
        var turned: ExactSceneGesture = host.snapshot!.row(UInt32(card.tag), .gesture)!
        turned.style_mask |= 4
        turned.rotate = 90
        ExactGestureBridge.sync(card, in: host, row: turned, dsl: "pan")
        session.display(at: time)
        let rotated = card.transform.b
        host.gestureFace(UInt32(card.tag))
        time += 3
        session.display(at: time)
        let restored = card.transform.b
        @MainActor func pointer(_ handle: String) -> (UInt32, Double) -> Void {
          var node = UInt64(view(handle).tag)
          return { phase, x in
            time += 0.2
            _ = exact_gesture_step_pointer(
              session.raw, 1, phase, x, 0, time, .infinity, .infinity, &node, 1)
            session.display(at: time)
          }
        }
        @MainActor func dragPhoto(_ name: String) -> [CGFloat] {
          let target = view(name)
          let step = pointer("drag-" + name)
          step(0, 0)
          step(1, -12)
          // Move 75 points after crossing the recognition threshold.
          step(1, -87)
          let held = target.transform.tx
          host.syncTransform(UInt32(target.tag))
          let reapplied = target.transform.tx
          step(3, -87)
          return [held, reapplied]
        }
        @MainActor func follow(
          _ handle: String, _ target: String, _ label: String, ends: [UInt32] = [3, 2]
        ) -> [CGFloat] {
          let step = pointer(handle)
          let source = view(target)
          let mark = view(label)
          var samples: [CGFloat] = []
          for end in ends {
            step(0, 0)
            step(1, 12)
            let start = 12 - source.transform.tx
            step(1, start + 32)
            samples += [source.transform.tx, mark.alpha]
            host.syncMotionApply([UInt32(source.tag), UInt32(mark.tag)])
            samples.append(mark.alpha)
            if end == 2 {
              step(1, start + 64)
              samples += [source.transform.tx, mark.alpha]
            }
            step(end, start + (end == 2 ? 64 : 32))
            if handle == target { host.gestureFace(UInt32(source.tag)) }
            time += 3
            session.display(at: time)
            samples += [source.transform.tx, mark.alpha]
          }
          return samples
        }
        let pair = ["grip", "handle"].map { follow($0, "image", "second", ends: [3]) }
        ExactGestureBridge.detach(view("grip"))
        let handled = follow("handle", "image", "second")
        let image = view("image")
        let hint = view("second")
        let placed = image.transform
        ExactGestureBridge.detach(view("handle"))
        // The box can keep the same translation after the handle lets go of its transform.
        image.transform = placed
        host.syncMotionApply([UInt32(image.tag), UInt32(hint.tag)])
        let samples: [String: Any] = [
          "styled": styled, "unstyled": unstyled,
          "rotation": [rotated, restored],
          "photos": ["untimed", "opacity", "height"].map(dragPhoto),
          "detached": [image.transform.tx, hint.alpha],
          "direct": follow("direct", "direct", "first"),
          "pair": pair,
          "handle": handled,
          "swipe": swipe,
          "destinations": self.destinations(view("swipe"), in: host, time: &time),
          "mounted": mounted, "competing": onMount || onEdit, "fade": fading,
          "card": immediate, "midpoint": midpoint, "stopped": photo.transform.tx,
        ]
        let url = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
          .appendingPathComponent("timing.json")
        let stranded = self.observedPan(view("observed"), in: host, time: &time)
        let grid = view("grid")
        let chart = view("chart")
        let mixed = view("mixed").gestureRecognizers!.compactMap { $0 as? ExactGestureBridge }
          .first!
        let scroll = UIScrollView()
        scroll.contentSize = CGSize(width: 400, height: 400)
        let blocks = mixed.gestureRecognizer(
          mixed, shouldBeRequiredToFailBy: scroll.panGestureRecognizer)
        @MainActor func pinch(_ box: UIView, lift: Bool = false) {
          var node = UInt64(box.tag)
          @MainActor func step(_ id: UInt32, _ phase: UInt32, _ x: Double) {
            time += 0.01
            _ = exact_gesture_step_pointer(
              session.raw, id, phase, x, 0, time, .infinity, .infinity, &node, 1)
          }
          step(1, 0, 0)
          step(2, 0, 100)
          step(2, 1, 150)
          session.drainCommits()
          if lift {
            step(2, 2, 150)
            step(1, 2, 0)
          }
        }
        var row: ExactSceneGesture = host.snapshot!.row(UInt32(grid.tag), .gesture)!
        // A bridge whose node has left the snapshot must not swallow the grid's queued release.
        let gone = UIView()
        row.node = 100000
        ExactGestureBridge.sync(gone, in: host, row: row, dsl: "pinch")
        pinch(grid, lift: true)
        ExactGestureBridge.detach(gone)
        pinch(grid)
        grid.removeFromSuperview()
        ExactGestureBridge.detach(grid)
        pinch(chart)
        row.node = UInt32(chart.tag)
        ExactGestureBridge.sync(chart, in: host, row: row, dsl: "tap(taps=2)")
        let deadline = CACurrentMediaTime() + 3
        @MainActor func finish() {
          let ends = host.snapshot!.text(UInt32(view("ends").tag))
          if ends != "a150a100b100", CACurrentMediaTime() < deadline {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.05, execute: finish)
            return
          }
          var result = samples
          result["ends"] = ends
          result["stranded"] = stranded
          result["midpointOfPinch"] = host.snapshot!.text(UInt32(view("midpoint").tag))
          result["blocks"] = blocks
          try! JSONSerialization.data(withJSONObject: result).write(to: url, options: .atomic)
        }
        DispatchQueue.main.async(execute: finish)
      }
    }
  }

  private func observedPan(_ photo: UIView, in host: SessionView, time: inout Double) -> Int {
    let session = GestureSessionHost.forHost(host)
    let bridge = photo.gestureRecognizers!.compactMap { $0 as? ExactGestureBridge }.first!
    let event = UIEvent()
    func send(_ touch: PhotoTouch, _ phase: UITouch.Phase, _ x: CGFloat, _ y: CGFloat) {
      time += 0.02
      touch.photo = photo
      touch.time = time
      touch.point = host.convert(CGPoint(x: x, y: y), to: nil)
      switch phase {
      case .began: bridge.touchesBegan([touch], with: event)
      case .moved: bridge.touchesMoved([touch], with: event)
      default: bridge.touchesEnded([touch], with: event)
      }
    }
    let a = PhotoTouch()
    let b = PhotoTouch()
    send(a, .began, 60, 240)
    send(b, .began, 140, 240)
    send(b, .moved, 180, 240)
    send(b, .ended, 180, 240)
    send(a, .ended, 60, 240)
    bridge.reset()
    send(a, .began, 60, 240)
    send(a, .moved, 60, 200)
    send(a, .moved, 60, 160)
    precondition(session.owns(a, bridge))
    bridge.reset()
    return session.gestureCommits().count
  }

  private func destinations(_ box: UIView, in host: SessionView, time: inout Double) -> [String:
    [CGFloat]]
  {
    let session = GestureSessionHost.forHost(host)
    var node = UInt64(box.tag)
    var row: ExactSceneGesture = host.snapshot!.row(UInt32(node), .gesture)!
    defer { exact_gesture_set_still(session.raw, false) }

    func drag(_ dsl: String, still: Bool = false, addTravel: Bool = false, cancel: Bool = false)
      -> [CGFloat]
    {
      let vertical = dsl.hasPrefix("detents")
      func place(_ value: Float) {
        row.tx = vertical ? 0 : value
        row.ty = vertical ? value : 0
        ExactGestureBridge.sync(box, in: host, row: row, dsl: dsl)
      }
      func position() -> CGFloat { vertical ? box.transform.ty : box.transform.tx }
      func step(_ phase: UInt32, _ distance: Double) {
        time += 0.2
        _ = exact_gesture_step_pointer(
          session.raw, 1, phase, vertical ? 0 : distance, vertical ? distance : 0,
          time, .infinity, .infinity, &node, 1)
        session.display(at: time)
      }

      ExactGestureBridge.detach(box)
      exact_gesture_set_still(session.raw, still)
      place(160)
      step(0, 0)
      step(1, 20)
      step(1, 80)
      var samples = [position()]
      place(40)
      samples.append(position())
      step(1, 80)
      samples.append(position())
      _ = session.gestureCommits()
      step(cancel ? 3 : 2, 80)
      if addTravel {
        let release = session.gestureCommits().first {
          $0.0 == node && $0.1 == SceneNativeEvent.panrelease.rawValue
        }!
        let dx = Float(release.2.split(separator: ",")[2])!
        place(160 + dx)
      }
      samples.append(position())
      for elapsed in [1.0 / 60, 5] {
        time += elapsed
        session.display(at: time)
        samples.append(position())
      }
      return samples
    }
    // A sheet and a photo choose their own destination on release. Cancellation
    // exposes the authored destination that the finger held back.
    let sheet = "detents(translate, 40, 160, 240)"
    return [
      "pan": drag("pan(x)"),
      "still": drag("pan(x)", still: true),
      "addTravel": drag("pan(x)", addTravel: true),
      "swipe": drag("swipe(both, knee=100)"),
      "cancelSheet": drag(sheet, cancel: true),
      "cancelPhoto": drag("photo-transform()", cancel: true),
      "sheet": drag(sheet),
      "photo": drag("photo-transform()"),
    ]
  }

  private func replaceSwipe(_ card: UIView, in host: SessionView) -> [CGFloat] {
    let session = GestureSessionHost.forHost(host)
    var node = UInt64(card.tag)
    let row: ExactSceneGesture = host.snapshot!.row(UInt32(node), .gesture)!
    var time = CACurrentMediaTime() + 6
    func drag(_ distance: Double) -> CGFloat {
      for (phase, x) in [(0, 0.0), (1, 12.0), (1, 12 + distance), (2, 12 + distance)] {
        time += 0.2
        _ = exact_gesture_step_pointer(
          session.raw, 1, UInt32(phase), x, 0, time, .infinity, .infinity, &node, 1)
      }
      time += 3
      session.display(at: time)
      return card.transform.tx
    }
    let left = drag(100)
    ExactGestureBridge.sync(card, in: host, row: row, dsl: "swipe(both, commit=120)")
    time += 3
    session.display(at: time)
    return [left, card.transform.tx, drag(-90), drag(100)]
  }
}
