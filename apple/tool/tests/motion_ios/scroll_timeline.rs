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
    sample(4, 0.25)
    clock.reduceMotionOverride = true
    NotificationCenter.default.post(name: UIAccessibility.reduceMotionStatusDidChangeNotification, object: nil)
    sample(8, 1)
    clock.reduceMotionOverride = false
    root.refreshMotionAppearance()
    sample(8, 0.5)
    tree.keyframeWires[3] = Array({step:?}.utf8)
    root.syncMotionApply([3])
    sample(7, 0)
    sample(8, 1)
    sample(7, 0)
    tree.keyframeWires[3] = Array({food:?}.utf8)
    tree.keyframeAnims[2] = nil
    root.syncMotionApply([2, 3])
    check(food.alpha == 1 && bar.alpha == 1, "an absent source left a pose")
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
  }}
"#
    )
}
