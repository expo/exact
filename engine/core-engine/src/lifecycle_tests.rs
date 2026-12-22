#[test]
fn draining_a_viewport_burst_releases_the_queue() {
    let plan = contract::compile("component App\n  view\n    text \"Ready\"\n").unwrap();
    let mut host = Lifecycle::select(crate::failure_tests::grid_engine(&plan, 1, 240.));
    host.open("/").unwrap();
    for i in 0..QUEUE_BOUND {
        let viewport = Viewport {
            width: 360. + i as f32,
            height: 240.,
            font: 16.,
        };
        assert_eq!(host.post_viewport(viewport), Verdict::Queued);
    }
    for _ in 0..QUEUE_BOUND {
        assert_eq!(host.run(), Verdict::Accepted);
    }
    assert_eq!(host.viewports.capacity(), 0);

    let next = Viewport {
        width: 420.,
        height: 240.,
        font: 16.,
    };
    assert_eq!(host.post_viewport(next), Verdict::Queued);
    let small = host.viewports.capacity();
    assert_eq!(host.run(), Verdict::Accepted);
    assert_eq!(host.viewports.capacity(), small);
}
