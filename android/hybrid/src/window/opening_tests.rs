use exact_engine_api::{SafeAreaInsets, Viewport};

/// The host reports its window once more when it knows whether the page is inside the bars. That lays out nothing, for
/// a page whose plan says so and for one that asks for the whole window as it opens.
#[test]
fn a_page_opens_in_the_size_that_the_host_reports_next() {
    // A phone measures in fractions, which the engine keeps in 1/64.
    let window = Viewport {
        width: 1080. / 2.75,
        height: 2340. / 2.75,
        font: 16.,
    };
    let bars = SafeAreaInsets {
        top: 145. / 2.75,
        bottom: 57. / 2.75,
        ..Default::default()
    };
    for (fit, whole, passes) in [
        ("", false, 1),
        ("viewport-fit=\"cover\"", true, 1),
        ("viewport-fit=(all ? \"cover\" : \"auto\")", true, 2),
    ] {
        let source = format!(
            "component App:\n  state all = true\n  view:\n    main height=\"100%\" {fit}:\n      text \"Page\"\n"
        );
        let plan = contract::compile(&source).unwrap().encode();
        let mut host = crate::Session::boot(&plan, 1, window, bars, crate::FixedMeasure).unwrap();
        assert_eq!(host.viewport_cover(), whole, "{fit}");
        let height = host.engine().viewport_sample().height;
        assert_eq!(height.round(), if whole { 851. } else { 777. }, "{fit}");
        assert_eq!(host.engine().viewport_layout_pass(), passes, "{fit}");
        // Each turn of the layout counts from 0.
        let turn = |host: &crate::Session| host.engine().work().unwrap().1.solver_work;
        let before = turn(&host);
        assert_ne!(before, 0);
        let padding = host.resize_window(window, bars, 0., !whole, 0);
        assert_eq!(padding, Some(bars.bottom));
        assert_eq!(turn(&host), before, "{fit}");
    }
}
