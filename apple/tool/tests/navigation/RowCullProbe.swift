import UIKit

private final class HitWitness: SceneControl {
  var visits = 0
  override func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
    visits += 1
    return super.point(inside: point, with: event)
  }
}

private final class Picture: UIView {
  var duringDraw: (() -> Void)?
  var drawn = false
  override func drawHierarchy(in rect: CGRect, afterScreenUpdates: Bool) -> Bool {
    drawn = true
    duringDraw?()
    return true
  }
}

@main
@MainActor
struct RowCullProbe {
  static func check(_ cond: Bool, _ msg: String) {
    if !cond {
      fputs("FAIL: \(msg)\n", stderr)
      exit(2)
    }
  }

  static func main() {
    print("sizes", class_getInstanceSize(SceneBox.self), class_getInstanceSize(SceneControl.self))
    let host = SessionView(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
    let scroll = SceneScroll(frame: CGRect(x: 0, y: 0, width: 390, height: 800))
    scroll.host = host
    host.addSubview(scroll)
    // A list: one section taller than the band, holding 80 rows of 44 pt and a paint layer.
    let section = SceneBox(frame: CGRect(x: 0, y: 0, width: 390, height: 80 * 44))
    scroll.addSubview(section)
    var rows: [UIView] = []
    for i in 0..<80 {
      let frame = CGRect(x: 0, y: CGFloat(i) * 44, width: 390, height: 44)
      let row: UIView = i == 40 ? SceneControl(frame: frame) : SceneBox(frame: frame)
      section.addSubview(row)
      rows.append(row)
    }
    let paint = CALayer()
    paint.frame = CGRect(x: 0, y: 60 * 44, width: 390, height: 1)
    section.layer.addSublayer(paint)
    let label = UILabel(frame: CGRect(x: 0, y: 70 * 44, width: 390, height: 20))
    section.addSubview(label)
    scroll.contentSize = section.bounds.size
    rows[50].isHidden = true
    let fade = CABasicAnimation(keyPath: "opacity")
    fade.duration = 100
    rows[75].layer.add(fade, forKey: "fade")
    func layout(_ y: CGFloat) {
      scroll.contentOffset.y = y
      scroll.setNeedsLayout()
      scroll.layoutIfNeeded()
    }

    // The band is the port and 200 pt each way: rows 0 to 22 at the top.
    layout(0)
    check(!section.layer.isHidden, "the section taller than the band was hidden")
    check(rows[60].layer.isHidden, "a far row stayed in the render tree")
    check(!rows[22].layer.isHidden && rows[23].layer.isHidden, "the band missed 200 pt")
    check(rows[40].layer.isHidden, "a far control stayed in the render tree")
    check(!rows[60].isHidden && !rows[40].isHidden, "a culled row left accessibility")
    check(paint.isHidden, "a far paint layer stayed in the render tree")
    check(!label.layer.isHidden, "the cull hid a view it does not own")
    check(!rows[75].layer.isHidden, "an animating row was hidden")
    check(rows[50].isHidden, "a row the scene hid read as shown")
    let hit = CGPoint(x: 10, y: 60 * 44 + 10)
    check(section.hitTest(hit, with: nil) !== rows[60], "hit testing walked into a culled row")

    let descendant = HitWitness(frame: rows[60].bounds)
    rows[60].addSubview(descendant)
    _ = section.hitTest(CGPoint(x: 10, y: 10), with: nil)
    check(descendant.visits == 0, "mayHit visited a culled descendant")
    descendant.removeFromSuperview()

    scroll.contentSize.width += 26
    layout(0)
    check(rows[60].layer.isHidden, "26 pt of sideways overflow disabled culling")
    scroll.contentSize.width = 390 + 80 * 44 - 800
    layout(0)
    layout(0)
    check(!rows[60].layer.isHidden && !paint.isHidden, "a two-axis list stayed culled")
    scroll.contentSize.width = 390
    layout(0)

    // A write from the scene wins over the cull until the next layout.
    rows[61].isHidden = true
    check(rows[61].isHidden && rows[61].layer.isHidden, "the scene's hide was lost")
    rows[62].isHidden = false
    check(!rows[62].layer.isHidden, "the scene's show was lost")

    layout(2400)
    check(!rows[60].layer.isHidden && !rows[60].isHidden, "a row in the port stayed culled")
    check(section.hitTest(hit, with: nil) === rows[60], "a shown row missed its hit")
    check(rows[61].isHidden && rows[61].layer.isHidden, "the cull showed a row the scene hid")
    check(rows[50].isHidden && rows[50].layer.isHidden, "the cull showed a row the scene hid")
    check(!paint.isHidden, "a near paint layer stayed hidden")
    check(rows[0].layer.isHidden && !rows[0].isHidden, "the top rows stayed in the render tree")

    check(
      rows[0].hitTest(CGPoint(x: 10, y: 10), with: nil) == nil, "a culled row answered its own hit")

    // A moving section keeps its rows until it lands: they are placed where it will be.
    section.layer.add(fade, forKey: "move")
    layout(2400)
    check(!rows[0].layer.isHidden, "a moving section's rows were culled")
    section.layer.removeAnimation(forKey: "move")
    layout(2400)
    check(rows[0].layer.isHidden, "the rows stayed shown after the section landed")

    // A list out of the window shows its rows after an apply; so does a shared picture.
    cullAfterApply(SessionView())
    check(rows[0].layer.isHidden, "an unrelated apply showed the row")
    cullAfterApply(host)
    check(!rows[0].layer.isHidden, "a list that left the window kept its rows culled")
    layout(2400)
    let window = UIWindow(frame: host.bounds)
    window.addSubview(host)
    let second = SessionView(frame: host.bounds)
    window.addSubview(second)
    let picture = Picture(frame: rows[0].bounds)
    rows[0].addSubview(picture)
    for owner in [second, host] {
      let peer = SceneScroll(frame: scroll.frame)
      peer.host = owner
      owner.addSubview(peer)
      let box = SceneBox(frame: CGRect(x: 0, y: 2400, width: 300, height: 44))
      let first = SceneBox(frame: CGRect(x: 0, y: 0, width: 300, height: 44))
      peer.addSubview(first)
      peer.addSubview(box)
      peer.contentSize = scroll.contentSize
      peer.layoutIfNeeded()
      check(box.layer.isHidden, "peer row was never culled")
      peer.contentOffset.y = 2350
      picture.duringDraw = {
        layout(2400)
        check(!rows[0].layer.isHidden, "a shared picture lost its culled rows")
        peer.layoutIfNeeded()
      }
      _ = renderSharePicture(picture)
      check(picture.drawn, "the picture did not draw")
      check(
        first.layer.isHidden && !box.layer.isHidden
          && box.hitTest(CGPoint(x: 10, y: 10), with: nil) === box,
        owner === second ? "sharing paused another session" : "sharing paused a sibling list")
      picture.drawn = false
      picture.duringDraw = nil
      peer.removeFromSuperview()
      layout(2400)
      check(rows[0].layer.isHidden, "the rows stayed shown after the share")
    }

    // A culled row the scene moves into another list is shown there.
    let other = SceneScroll(frame: CGRect(x: 0, y: 0, width: 390, height: 800))
    other.host = host
    host.addSubview(other)
    let page = SceneBox(frame: CGRect(x: 0, y: 0, width: 390, height: 2000))
    other.addSubview(page)
    other.contentSize = page.bounds.size
    rows[1].frame.origin.y = 0
    page.addSubview(rows[1])
    other.setNeedsLayout()
    other.layoutIfNeeded()
    check(!rows[1].layer.isHidden, "a row moved into another list stayed culled")

    let moved = SceneBox(frame: CGRect(x: 0, y: 2400, width: 300, height: 44))
    let ink = CALayer()
    ink.frame = moved.frame
    weak var gone: SceneScroll?
    autoreleasepool {
      let source = SceneScroll(frame: scroll.frame)
      source.host = host
      source.contentSize = scroll.contentSize
      source.addSubview(moved)
      source.layer.addSublayer(ink)
      source.setNeedsLayout()
      source.layoutIfNeeded()
      check(moved.layer.isHidden && ink.isHidden, "the source never culled the pair")
      moved.frame.origin.y = 0
      ink.frame = moved.frame
      page.addSubview(moved)
      page.layer.addSublayer(ink)
      gone = source
    }
    check(gone == nil, "the cull retained the source list")
    other.setNeedsLayout()
    other.layoutIfNeeded()
    check(!moved.layer.isHidden && !ink.isHidden, "a moved paint layer stayed culled")

    // A list that fits its port culls nothing.
    scroll.contentSize = CGSize(width: 390, height: 700)
    layout(0)
    check(!rows[60].layer.isHidden && !rows[0].layer.isHidden, "a list that fits stayed culled")
    print("ROW_CULL_PASSED")
    exit(0)
  }
}
