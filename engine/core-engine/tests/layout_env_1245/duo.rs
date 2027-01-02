use super::*;

#[cfg(all(exact_native, not(exact_host_appkit)))]
#[test]
fn tab_accessory_fits_the_capsule_and_withdraws_its_allocation() {
    let plan = compile(
        r#"
routes nav:
  tab home "/"
  tab more "/more"
component App:
  action pick(tab: string):
    nav = select(nav, tab)
  view:
    column navigationKey=`${top(nav).id}` width="100%" height="100%":
      column flex=1 position="relative":
        for t in nav.tabs key=t.name:
          column role="tabpanel" id=`panel-${t.name}` position="absolute" inset=0:
            for e in t.stack key=e.id:
              column navigationKey=`${e.id}` position="absolute" inset=0:
                text t.name
      row navigationTabAccessory=(nav.tab == "home") height=52 align-items="center" padding="0 16px":
        text "250 ml" flex=1
        button "Undo" width=56 height=36 press=pick("more")
      row role="tablist" toolbarPlacement="sidebar-adaptable":
        for tab in ["home", "more"] key=tab:
          button role="tab" aria-controls=`panel-${tab}` aria-selected=(nav.tab == tab) press=pick(tab):
            image "symbol:book"
            text tab
"#,
    );
    let mut inputs = host(sample_at(466., 678.).viewport());
    inputs.column = exact_core_plan::StyleColumn::Ios;
    let links = exact_core_link::dynamic(inputs.column);
    const SELECT: u32 = u32::MAX & !exact_core_plan::MUTATION_OWNERS;
    let mut engine =
        CoreEngine::<true, true, true, SELECT>::product(&plan, 1, inputs, links).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    let owner = |node| ContentOwnerId {
        node,
        generation: scene.item(node).unwrap().node.generation,
    };
    let (&node, _) = scene
        .rows::<exact_scene::TabBarAccessory>()
        .iter()
        .next()
        .unwrap();
    let strip = owner(node as u32);
    let undo = owner(scene.item(strip.node).unwrap().children[1]);
    let frame = |scene: &Snapshot, id: ContentOwnerId| {
        let n = &scene.item(id.node).unwrap().node;
        (n.x, n.y, n.width, n.height)
    };
    let original = frame(&scene, strip);
    for (width, height) in [(290., 48.), (190., 38.), (346., 48.)] {
        let report = OwnerSample {
            width,
            height,
            safe_area: SafeAreaInsets::default(),
            cover: 1,
        };
        assert_eq!(engine.update_owner(undo, Some(report)), Verdict::AppRefused);
        assert_eq!(engine.update_owner(strip, Some(report)), Verdict::Accepted);
        sync_snapshot(&mut engine, &mut scene);
        assert_eq!(frame(&scene, strip), (0., 0., width, height));
        let (x, y, w, h) = frame(&scene, undo);
        assert_eq!(x + w, width - 16.);
        assert_eq!(2. * y + h, height);
        assert_eq!(engine.update_owner(strip, Some(report)), Verdict::Idle);
    }
    engine.post(exact_engine_api::Event::Press { node: undo.node });
    assert_eq!(engine.run(), Verdict::Accepted);
    sync_snapshot(&mut engine, &mut scene);
    assert!(scene
        .row::<exact_scene::TabBarAccessory>(strip.node)
        .is_none());
    assert_eq!(engine.update_owner(strip, None), Verdict::Accepted);
    sync_snapshot(&mut engine, &mut scene);
    assert_eq!(frame(&scene, strip), original);
}

#[test]
fn duo_reading_body_tracks_the_strip_without_centering_the_opposite_margin() {
    // Compile the actual app styles without its native hatches or data sources.
    let app = include_str!("../../../../apps/duo-lab/app.contract");
    let start = app.find("style ReadingBody:").unwrap();
    let end = start + app[start..].find("\nstyle ").unwrap();
    let offsets = &app[app.find("  derive gutter =").unwrap()..];
    let offsets = &offsets[..offsets.find("  action ").unwrap()];
    let plan = compile(&format!(
        r#"{}
component App:
  derive twoAcross = false
{offsets}
  view:
    column width="100%":
      column class=ReadingBody:
        view testId="line" width="100%" height=20
      column margin-left=paneLeft margin-right=paneRight padding-left=panePadLeft padding-right=panePadRight:
        row testId="header" padding-left=16 padding-right=16:
          view testId="note" width="100%" height=20
"#,
        &app[start..end]
    ));
    let mut sample = sample_at(466., 678.);
    let mut engine = CoreEngine::new(&plan, 1, host(sample.viewport())).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    for (strip_left, strip_right, margin_left, margin_right, x) in
        [(0., 84., 20., 84., 20.), (84., 0., 84., 20., 100.)]
    {
        let mut edges = [[0.; 4]; 5];
        edges[0] = [0., strip_right, 0., strip_left];
        edges[2] = [0., margin_right, 0., margin_left];
        // Readable content centers the remaining width, losing the asymmetry.
        edges[4] = [0., 52., 0., 52.];
        sample.regions = LayoutRegions::some(edges);
        assert_eq!(engine.resize_with_sample(sample), Verdict::Accepted);
        sync_snapshot(&mut engine, &mut scene);
        assert_eq!(node_frame(&mut engine, &scene, "line"), (x, 16., 346., 20.));
        let header = node_frame(&mut engine, &scene, "header");
        let note = node_frame(&mut engine, &scene, "note");
        assert_eq!((header.0 + note.0, note.2), (x, 346.));
    }
}

// Measured on the two orientations of the inner panel, iOS 27.1.
pub(super) fn duo_poses() -> (ViewportSample, ViewportSample) {
    let mut book = sample_at(951., 669.);
    book.fold = duo_fold();
    let mut laptop = sample_at(669., 951.);
    laptop.fold = ViewportFold {
        posture: 1,
        cols: 1,
        rows: 2,
        separating: true,
        hinge_y: 455.5,
        hinge_h: 40.,
        segment_count: 2,
        segments: [
            SegmentRect::new(0., 0., 669., 455.5),
            SegmentRect::new(0., 495.5, 669., 455.5),
            SegmentRect::default(),
            SegmentRect::default(),
        ],
        ..ViewportFold::continuous()
    };
    book.safe_area = SafeAreaInsets {
        top: 0.,
        right: 84.,
        bottom: 34.,
        left: 0.,
    };
    laptop.safe_area = SafeAreaInsets {
        top: 82.,
        right: 0.,
        bottom: 34.,
        left: 0.,
    };
    let mut corners = [[0.; 4]; 5];
    corners[0] = [16., 84., 34., 16.];
    book.regions = LayoutRegions::some(corners);
    corners[0] = [82., 16., 34., 16.];
    laptop.regions = LayoutRegions::some(corners);
    (book, laptop)
}

#[test]
fn duo_panes_stay_in_their_segments_when_the_document_is_taller_than_the_screen() {
    let arrangement = include_str!("../../../../apps/duo-lab/arrangement.contract");
    let pane = &arrangement[arrangement.find("component Pane:").unwrap()..];
    let plan = compile(&format!(
        r#"type Pose = {{
  horizontalViewportSegments: number,
  verticalViewportSegments: number,
}}

component App:
  resource viewport = exactViewport() as shape Pose
  derive across = viewport.horizontalViewportSegments == 2
  derive down = viewport.verticalViewportSegments == 2
  view:
    column width="100%" height="100%" position="relative":
      Pane(name="Workspace", prefix="first", anchored=true, leading=true, across=across, down=down)
      Pane(name="Activity", prefix="second", anchored=true, leading=false, across=across, down=down)

{pane}
"#
    ));
    let (book, laptop) = duo_poses();
    let mut engine = CoreEngine::new(&plan, 1, host(book.viewport())).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    sync_snapshot(&mut engine, &mut scene);
    let draft = node_id(&mut engine, "first-draft");
    let add = node_id(&mut engine, "second-increment");
    for event in [
        exact_engine_api::Event::Text {
            node: draft,
            text: "keep this".into(),
        },
        exact_engine_api::Event::Press { node: add },
    ] {
        assert_eq!(engine.post(event), Verdict::Queued);
        assert_eq!(engine.run(), Verdict::Accepted);
        sync_snapshot(&mut engine, &mut scene);
    }
    for sample in [book, laptop, book] {
        assert_eq!(engine.resize_with_sample(sample), Verdict::Accepted);
        sync_snapshot(&mut engine, &mut scene);
        assert_eq!(node_id(&mut engine, "first-draft"), draft);
        assert_eq!(node_text(&mut engine, &scene, "first-echo"), "keep this");
        assert_eq!(node_text(&mut engine, &scene, "second-count"), "1");
        assert_eq!(node_text(&mut engine, &scene, "first-count"), "0");
        assert_eq!(
            node_text(&mut engine, &scene, "second-row-40"),
            "Activity 40"
        );
        // The top edge of the lower pane meets the hinge, clear of the 82pt top bar.
        let first = node_frame(&mut engine, &scene, "first-draft");
        let second = node_frame(&mut engine, &scene, "second-draft");
        let top = if sample.fold.rows == 2 { 82. } else { 0. };
        assert_eq!(first.1 - second.1, top);
        for (id, rect) in ["first-pane", "second-pane"]
            .into_iter()
            .zip(sample.fold.segments)
        {
            assert_eq!(
                node_frame(&mut engine, &scene, id),
                (rect.x, rect.y, rect.width, rect.height),
                "{id}"
            );
        }
    }
}
