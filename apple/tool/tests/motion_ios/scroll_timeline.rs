use super::{anim_op, wire};
use exact_scene::motion::{encode_base64_motion, WireAnim, WireEasing, WireTimeline};

pub(super) fn checks() -> String {
    let encode =
        |tracks: &[WireAnim], timeline| encode_base64_motion(tracks, &[], Some(&timeline)).unwrap();
    let source = encode(
        &[],
        WireTimeline {
            source: 1,
            horizontal: true,
            ..Default::default()
        },
    );
    let scope = encode(
        &[],
        WireTimeline {
            scope: vec![1, 2],
            ..Default::default()
        },
    );
    let mut fade = anim_op("fade", 1000., 0., 1., 0, 3, false, 0., 1.);
    fade.stops[1].translate = Some([32., 0., 0., 0.]);
    let range = WireTimeline {
        consumer: 1,
        range: [0., 16.],
        ..Default::default()
    };
    let food = encode(&[fade.clone()], range.clone());
    let drag = |horizontal| {
        encode(
            &[],
            WireTimeline {
                source: 1,
                horizontal,
                drag: true,
                ..Default::default()
            },
        )
    };
    let (across, down) = (drag(true), drag(false));
    let share = encode(
        &[fade.clone()],
        WireTimeline {
            percent_mask: 2,
            ..range.clone()
        },
    );
    let back = encode(
        &[fade.clone()],
        WireTimeline {
            range: [16., 0.],
            ..range.clone()
        },
    );
    let mut responsive = fade.clone();
    responsive.stops[0].opacity = None;
    responsive.stops[1].opacity = Some(0.);
    responsive.stops[1].translate = Some([0., 0., 100., 0.]);
    for stop in &mut responsive.stops {
        stop.background = Some([0xff00_00ff, 0x00ff_00ff]);
    }
    let responsive = encode(&[responsive], range.clone());
    let descending = encode(
        &[fade.clone()],
        WireTimeline {
            range: [80., 20.],
            percent_mask: 3,
            ..range.clone()
        },
    );
    let step = encode(
        &[fade.clone()],
        WireTimeline {
            range: [8., 8.],
            ..range.clone()
        },
    );
    fade.easing = WireEasing::PiecewiseLinear(vec![(0., 0.), (0.5, 0.8), (1., 1.)]);
    let timed = wire(&[fade.clone()], &[]);
    let indicator = encode(
        &[fade],
        WireTimeline {
            range: [4., 50.],
            percent_mask: 2,
            ..range
        },
    );
    format!(
        r#"
  do {{
    let tree = Snapshot()
    let root = SessionView(frame: window.bounds)
    window.addSubview(root)
    defer {{ root.removeFromSuperview() }}
    root.snapshot = tree
    func install(_ id: UInt32, _ view: UIView, _ parent: Int64, _ wire: String) {{
      view.tag = Int(id)
      root.views[id] = view
      root.addSubview(view)
      tree.parents[id] = parent
      tree.nodes[id] = ExactSceneNode(node: id, generation: 1, width: 100, height: 48)
      tree.keyframeAnims[id] = ExactSceneKeyframeAnim(node: id, flags: id > 2 ? 1 : 0)
      tree.keyframeWires[id] = Array(wire.utf8)
    }}
    let port = UIScrollView(frame: CGRect(x: 0, y: 0, width: 100, height: 48))
    port.contentInsetAdjustmentBehavior = .never
    port.contentSize = CGSize(width: 140, height: 48)
    port.contentInset.left = 4
    let food = UILabel(), bar = UIView()
    install(1, UIView(), -1, {scope:?})
    install(2, port, 1, {source:?})
    install(3, food, 2, {food:?})
    install(4, bar, 1, {indicator:?})
    root.syncMotionApply([1, 2, 3, 4])
    let clock = MotionHost.attached(to: root)!
    clock.reduceMotionOverride = false
    root.refreshMotionAppearance()
    func sample(_ x: CGFloat, _ value: CGFloat) {{
      port.contentOffset.x = x - 4
      check(abs(food.alpha - value) < 0.001, "Food opacity at \(x) was \(food.alpha)")
      check(abs(food.layer.transform.m41 - value * 32) < 0.01, "wrong scroll translation at \(x)")
      check(food.layer.animation(forKey: "exact.keyframe.0.opacity") == nil, "scroll started a clock")
    }}
    sample(-8, 0)
    sample(0, 0)
    sample(8, 0.5)
    sample(13, 0.8125)
    check(abs(bar.alpha - 0.8) < 0.001, "sibling missed the linear() midpoint")
    sample(16, 1)
    sample(64, 1)
    root.leftward = 2
    sample(36, 0.5)
    sample(44, 0)
    root.leftward = nil
    sample(4, 0.25)
    clock.reduceMotionOverride = true
    NotificationCenter.default.post(name: UIAccessibility.reduceMotionStatusDidChangeNotification, object: nil)
    sample(8, 1)
    clock.reduceMotionOverride = false
    root.refreshMotionAppearance()
    sample(8, 0.5)
    tree.keyframeWires[3] = Array({responsive:?}.utf8)
    root.overrideUserInterfaceStyle = .light
    root.syncMotionApply([3])
    check(food.layer.transform.m41 == 50 && food.layer.backgroundColor == clock.packedCGColor(0xff0000ff), "initial scroll pose")
    food.bounds.size = CGSize(width: 200, height: 48)
    root.syncMotionApply([3])
    check(food.layer.transform.m41 == 100, "resize lost percentage translation")
    root.overrideUserInterfaceStyle = .dark
    root.refreshMotionAppearance()
    check(food.layer.backgroundColor == clock.packedCGColor(0x00ff00ff), "stale timeline colour")
    tree.effects[3] = ExactSceneEffect(node: 3, opacity: 0.5)
    let transform = ExactSceneTransform(node: 3, tx: 10, ty: 0, tx_pct: 0, ty_pct: 0, tz: 0)
    tree.transforms[3] = transform
    root.syncMotionApply([3])
    root.reapplyMotionTransforms(MockRevision(transforms: [transform]))
    check(food.alpha == 0.25 && food.layer.transform.m41 == 105, "resting edit lost scroll pose")
    tree.effects[3] = nil
    tree.transforms[3] = nil
    tree.keyframeWires[3] = Array({descending:?}.utf8)
    root.syncMotionApply([3])
    sample(35, 0)
    sample(36, 1)
    port.contentSize.width = 80
    root.syncMotionApply([2])
    check(food.alpha == 1 && food.layer.transform.m41 == 0, "a negative extent started a timeline")
    port.contentSize.width = 140
    tree.keyframeWires[3] = Array({step:?}.utf8)
    root.syncMotionApply([3])
    sample(7, 0)
    sample(8, 1)
    sample(7, 0)
    tree.keyframeWires[3] = Array({food:?}.utf8)
    tree.keyframeAnims[2] = nil
    root.syncMotionApply([2, 3])
    check(food.alpha == 1 && bar.alpha == 1, "an absent source left a pose")
    check(port.delegate == nil, "unbound timeline kept its delegate")
    install(2, port, 1, {source:?})
    root.syncMotionApply([2])
    sample(6, 0.375)
    clock.resetRecycled(3, food, on: root)
    root.views[3] = nil
    install(5, food, 1, {timed:?})
    root.syncMotionApply([5])
    let timed = food.layer.animation(forKey: "exact.keyframe.0.opacity") as? CAKeyframeAnimation
    let values = timed?.values as? [NSNumber]
    check(values?.count == 3 && abs(values![1].doubleValue - 0.8) < 0.001, "timed linear() lost its knee")
    port.contentOffset.x = 0
    check(food.alpha == 1 && food.layer.transform.m41 == 0, "reused view followed its old source")
    MotionHost.detach(from: root)
    check(port.delegate == nil, "detached timeline kept its delegate")
    port.delegate = root
    root.syncMotionApply([1, 2, 4])
    MotionHost.detach(from: root)
    check(port.delegate === root, "timeline cleared a shared delegate")
  }}
  // A drag moves the consumers inside its element and beside it, in the frame that moves it.
  do {{
    let tree = Snapshot()
    let root = SessionView(frame: window.bounds)
    window.addSubview(root)
    defer {{ root.removeFromSuperview() }}
    root.snapshot = tree
    let card = UIView(), inside = UIView(), beside = UIView()
    for (id, view, parent, wire) in [
      (1, UIView(), -1, {scope:?}), (2, card, 1, {across:?}), (3, inside, 2, {food:?}),
      (4, beside, 1, {food:?}),
    ] as [(UInt32, UIView, Int64, String)] {{
      root.views[id] = view
      root.addSubview(view)
      tree.parents[id] = parent
      tree.nodes[id] = ExactSceneNode(node: id, generation: 1, width: 100, height: 48)
      tree.keyframeAnims[id] = ExactSceneKeyframeAnim(node: id, flags: id > 2 ? 1 : 0)
      tree.keyframeWires[id] = Array(wire.utf8)
    }}
    func shows(_ value: CGFloat, _ step: String) {{
      for mark in [inside, beside] {{
        check(abs(mark.alpha - value) < 0.001, "opacity \(mark.alpha) at \(step), not \(value)")
      }}
    }}
    // The app gives the card its place before a drag begins.
    tree.gestures[2] = ExactSceneGesture(tx: 4, ty: 12)
    root.syncMotionApply([1, 2, 3, 4])
    let clock = MotionHost.attached(to: root)!
    clock.reduceMotionOverride = false
    root.refreshMotionAppearance()
    shows(0.25, "the authored place")
    let gesture = GestureProbe(root, 2)
    root.gesture = gesture
    func move(_ x: Double, _ y: Double, _ value: CGFloat) {{
      gesture.values = [x, y, 1, 0, 1, -1]
      gesture.sampleAndApply(now: CACurrentMediaTime())
      check(card.layer.transform.m41 == x, "the card is not under the finger")
      shows(value, "\(x), \(y)")
    }}
    move(0, 12, 0)
    move(8, 12, 0.5)
    move(16, 12, 1)
    move(90, 12, 1)
    move(4, 12, 0.25)
    move(-8, 12, 0)
    move(8, 12, 0.5)
    // With Reduce Motion the card still follows the finger, and so do its marks.
    clock.reduceMotionOverride = true
    root.refreshMotionAppearance()
    shows(0.5, "Reduce Motion")
    move(12, 12, 0.75)
    clock.reduceMotionOverride = false
    root.refreshMotionAppearance()
    move(8, 12, 0.5)
    // An update during the drag keeps what the drag shows.
    root.syncMotionApply([1, 2, 3, 4])
    shows(0.5, "an update")
    tree.keyframeWires[2] = Array({down:?}.utf8)
    root.syncMotionApply([2])
    move(8, 12, 0.75)
    tree.keyframeWires[2] = Array({across:?}.utf8)
    for id: UInt32 in [3, 4] {{ tree.keyframeWires[id] = Array({share:?}.utf8) }}
    root.syncMotionApply([2, 3, 4])
    move(8, 12, 1)
    // A range that descends runs backwards.
    for id: UInt32 in [3, 4] {{ tree.keyframeWires[id] = Array({back:?}.utf8) }}
    root.syncMotionApply([3, 4])
    move(4, 12, 0.75)
    move(12, 12, 0.25)
    move(20, 12, 0)
    for id: UInt32 in [3, 4] {{ tree.keyframeWires[id] = Array({food:?}.utf8) }}
    root.syncMotionApply([3, 4])
    move(8, 12, 0.5)
    tree.gestures.removeValue(forKey: 2)
    root.gesture = nil
    root.syncMotionApply([2])
    shows(1, "a removed gesture")
    MotionHost.detach(from: root)
  }}
"#
    )
}
