use super::*;
use crate::canvas::{
    stream, Recorder, CLIP_RRECT, GLYPHS, IMAGE_DEF, IMAGE_RRECT, LAYER, PATH, RRECT,
    SURFACE_IMAGE_BASE,
};
use crate::presenter::access;
use crate::presenter::bars::look::{top_height, BarColors, Button, Inputs, Item, Layout, Top};
use crate::presenter::bars::tests::{barred, tap, APP};
use crate::text::TextEngine;
use exact_kernel::{Direction, ImageRendering};
use std::sync::Arc;
use tiny_skia::Pixmap;

fn solid_bitmap(w: u32, h: u32, rgba: [u8; 4]) -> Arc<Bitmap> {
    let mut pix = Pixmap::new(w, h).unwrap();
    for px in pix.pixels_mut() {
        *px =
            tiny_skia::PremultipliedColorU8::from_rgba(rgba[0], rgba[1], rgba[2], rgba[3]).unwrap();
    }
    let gate = exact_raster::Gate::new();
    let charge = gate
        .session()
        .reserve_allocation((w * h * 4) as u64)
        .unwrap()
        .charge();
    Arc::new(Bitmap::new(pix, (w, h), charge))
}

fn ops_kinds(ops: &[u32]) -> Vec<(usize, u32)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < ops.len() {
        out.push((i, ops[i]));
        i = stream::end(ops, i).expect("well-formed op");
    }
    out
}

fn avatar_app(box_body: &str) -> String {
    APP.replace(
        r#"                    text "Home" role="heading" aria-level=1 flex=1 testId="home-title""#,
        &format!(
            r##"                    button press=share aria-label="Account" testId="avatar"
                      box width=32 height=32 border-radius="50%" background-color="#2563eb"
{box_body}
                    text "Home" role="heading" aria-level=1 flex=1 testId="home-title""##
        ),
    )
}

#[test]
fn leading_initial_badge_paints_authored_circle_with_48dp_target_and_ripple_above() {
    let source =
        avatar_app(r##"                        text "CC" color="#ffffff" font-weight=600"##);
    let (mut p, _) = barred(&source);
    p.sync_bars();

    let (top_plan, _) = p.bar_plans();
    let top_plan = top_plan.expect("top bar");
    assert_eq!(top_plan.leading.len(), 1);
    let btn = &top_plan.leading[0];
    assert_eq!(btn.title, "Account");
    let badge = btn
        .badge
        .as_ref()
        .expect("leading button keeps its badge face");
    assert_eq!(badge.size, BADGE_SIZE);
    assert_eq!(badge.fill, [0x25, 0x63, 0xeb, 255]);
    assert_eq!(badge.ink, [255, 255, 255, 255]);
    assert_eq!(badge.text, "CC");
    assert!(badge.picture.is_none());
    assert!(badge.symbol.is_none());
    // 50% radius on 36 dp badge resolves to 18 dp circle on all four corners.
    assert_eq!(badge.corners, [(18.0, 18.0); 4]);

    // 48x48 dp touch target centered vertically in the 64 dp bar (below status bar edge 52).
    let (top_bar, _) = p.bars();
    let top_bar = top_bar.expect("shown top bar");
    let target = top_bar.targets[0];
    assert_eq!(target.rect.2, 48.0);
    assert_eq!(target.rect.3, 48.0);
    assert_eq!(target.rect.1, 52.0 + (top_height() - 48.0) / 2.0);

    // Pressing the leading badge target starts a ripple painted AFTER the badge face.
    let cx = target.rect.0 + target.rect.2 / 2.0;
    let cy = target.rect.1 + target.rect.3 / 2.0;
    p.bar_tool(crate::presenter::bars::TOP, 0, (cx, cy), 1, 100.0);
    let ripple = p.bars.ripple.expect("press started ripple");
    let layout = &p.bars.top.as_ref().unwrap().layout;
    let mut engine = p.text.borrow_mut();
    let ops = Recorder::record_surface(1.0, |r| {
        layout.paint(
            r,
            &mut engine,
            Some((ripple.1, Some((ripple.2, 180.0, false)))),
        );
    });
    drop(engine);

    let kinds = ops_kinds(&ops);
    let blue = u32::from_be_bytes([255, 0x25, 0x63, 0xeb]);
    let badge_fill_pos = kinds
        .iter()
        .position(|&(i, k)| k == RRECT && ops[i + 1] == blue)
        .expect("badge blue circle RRECT");
    let badge_text_pos = kinds[badge_fill_pos..]
        .iter()
        .position(|&(_, k)| k == GLYPHS)
        .expect("badge initial GLYPHS")
        + badge_fill_pos;
    // The 40 dp ripple RRECT paints after the badge circle and initials so it is visible on top.
    let ripple_pos = kinds
        .iter()
        .rposition(|&(i, k)| {
            k == RRECT
                && (f32::from_bits(ops[i + 4]) - 40.0).abs() < 0.01
                && (f32::from_bits(ops[i + 5]) - 40.0).abs() < 0.01
        })
        .expect("40 dp state-layer ripple RRECT");
    assert!(badge_fill_pos < badge_text_pos);
    assert!(
        badge_text_pos < ripple_pos,
        "badge ripple must draw over the filled avatar face: kinds={kinds:?}"
    );

    // Lifting inside the target invokes the button's press handler (`said = "shared"`).
    p.bar_tool(crate::presenter::bars::TOP, 1, (cx, cy), 1, 180.0);
    let kernel = p.host().kernel();
    let said_id = kernel
        .node_by_key(kernel.find_by_test_id("said")[0])
        .unwrap()
        .id;
    let said: String = kernel
        .node(said_id)
        .unwrap()
        .text_runs()
        .iter()
        .map(|r| &*r.text)
        .collect();
    assert_eq!(said, "shared");

    // Accessibility exposes one button with its authored aria-label, not its inner box.
    let (nodes, ..) = p.access_tree();
    let buttons: Vec<_> = nodes
        .iter()
        .filter(|n| n.role == access::role::BUTTON && n.name == "Account")
        .collect();
    assert_eq!(buttons.len(), 1);
}

#[test]
fn leading_symbol_badge_clips_material_glyph_to_authored_circle() {
    let source = avatar_app(r##"                        image "symbol:person" color="#ffffff""##);
    let (mut p, _) = barred(&source);
    p.sync_bars();

    let (top_plan, _) = p.bar_plans();
    let badge = top_plan.unwrap().leading[0]
        .badge
        .as_ref()
        .expect("symbol badge");
    assert_eq!(badge.symbol.as_deref(), Some("person"));
    assert!(badge.picture.is_none());

    let layout = &p.bars.top.as_ref().unwrap().layout;
    let mut engine = p.text.borrow_mut();
    let ops = Recorder::record_surface(1.0, |r| layout.paint(r, &mut engine, None));
    drop(engine);

    let kinds = ops_kinds(&ops);
    let blue = u32::from_be_bytes([255, 0x25, 0x63, 0xeb]);
    let fill_pos = kinds
        .iter()
        .position(|&(i, k)| k == RRECT && ops[i + 1] == blue)
        .expect("badge fill");
    let clip_pos = kinds[fill_pos..]
        .iter()
        .position(|&(_, k)| k == CLIP_RRECT)
        .expect("rounded clip pushed before symbol")
        + fill_pos;
    assert!(
        kinds[clip_pos..].iter().any(|&(_, k)| k == PATH),
        "material symbol PATH drawn inside badge clip"
    );
}

#[test]
fn decoded_badge_picture_paints_object_fit_repaints_on_late_load_and_emits_disjoint_surface_ids() {
    let source = avatar_app(
        r##"                        image "https://example.test/avatar.png" object-fit="cover"
                        text "CC" color="#ffffff""##,
    );
    let (mut p, _) = barred(&source);
    p.sync_bars();

    // Before decode finishes, the initial fallback renders and the bar queues the image size.
    let btn_id = p.bar_plans().0.unwrap().leading[0].node;
    let pic_id = p
        .host()
        .kernel()
        .header_badge(btn_id)
        .unwrap()
        .picture
        .expect("picture node id");
    assert!(
        p.images.bar_sizes.contains_key(&pic_id),
        "lifted header badge image must be tracked for decode"
    );
    assert!(p.bar_plans().0.unwrap().leading[0]
        .badge
        .as_ref()
        .unwrap()
        .picture
        .is_none());
    let rev_before = p.bars_revision();

    // Delivering a decoded rectangular bitmap during an active press triggers an in-place
    // top bar repaint WITHOUT cancelling the held press/ripple.
    let target_rect = p.bars.top.as_ref().unwrap().layout.targets[0].rect;
    let cx = target_rect.0 + target_rect.2 / 2.0;
    let cy = target_rect.1 + target_rect.3 / 2.0;
    p.bar_tool(crate::presenter::bars::TOP, 0, (cx, cy), 1, 100.0);
    assert_eq!(p.bars.pressed, Some((crate::presenter::bars::TOP, 0)));
    let bmp = solid_bitmap(80, 40, [0x10, 0x80, 0x40, 255]);
    p.images.bitmaps.insert(pic_id, bmp);
    p.sync_bars();
    assert!(
        p.bars_revision() > rev_before,
        "late decoded badge image must bump bars_revision"
    );
    assert_eq!(
        p.bars.pressed,
        Some((crate::presenter::bars::TOP, 0)),
        "late badge decode must preserve an active bar press"
    );
    p.bar_tool(crate::presenter::bars::TOP, 1, (cx, cy), 1, 120.0);
    assert!(p.bars.pressed.is_none());

    // object-fit: cover on an 80x40 image inside a 36x36 badge yields a 72x36 destination rect.
    let layout = &p.bars.top.as_ref().unwrap().layout;
    let Item::Badge(drawn) = &layout.items[0] else {
        panic!("expected leading badge item");
    };
    let (_, img_rect, _) = drawn.picture.as_ref().expect("decoded badge picture");
    assert!(
        (img_rect.2 - 72.0).abs() < 0.01,
        "cover width={}",
        img_rect.2
    );
    assert!(
        (img_rect.3 - 36.0).abs() < 0.01,
        "cover height={}",
        img_rect.3
    );
    assert!(
        drawn.text.is_none(),
        "fallback initials hide once the picture decodes"
    );

    // Recorder::for_surface emits disjoint positive surface IMAGE_DEF ids >= SURFACE_IMAGE_BASE.
    let mut engine = p.text.borrow_mut();
    let s1 = Recorder::record_surface(2.0, |r| layout.paint(r, &mut engine, None));
    let s2 = Recorder::record_surface(2.0, |r| layout.paint(r, &mut engine, None));
    drop(engine);
    let image_ids = |ops: &[u32]| -> (Vec<u32>, usize) {
        let mut defs = Vec::new();
        let mut draws = 0;
        for (i, k) in ops_kinds(ops) {
            if k == IMAGE_DEF {
                defs.push(ops[i + 1]);
            } else if k == IMAGE_RRECT {
                draws += 1;
            }
        }
        (defs, draws)
    };
    let (ids1, draws1) = image_ids(&s1);
    let (ids2, draws2) = image_ids(&s2);
    assert_eq!(ids1.len(), 1);
    assert_eq!(ids2.len(), 1);
    assert_eq!(draws1, 1, "badge image drawn clipped to rounded rect");
    assert_eq!(draws2, 1);
    assert!(ids1[0] >= SURFACE_IMAGE_BASE);
    assert!(ids2[0] > ids1[0], "each bar frame gets a fresh image id");

    // Navigating away clears the stale bar badge image entry.
    tap(&mut p, "open").unwrap();
    p.sync_bars();
    assert!(
        !p.images.bar_sizes.contains_key(&pic_id),
        "leaving the route drops its bar image size entry"
    );
}

#[test]
fn disabled_large_font_and_rtl_badges_behave_cleanly() {
    let mut engine = TextEngine::from_font_files(
        &[std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/fixtures/fonts/assets"
        ))],
        "DejaVu Sans",
    );
    let bmp = solid_bitmap(36, 36, [0x44, 0x55, 0x66, 255]);
    let badge = Badge {
        size: BADGE_SIZE,
        fill: [0x25, 0x63, 0xeb, 255],
        ink: [255, 255, 255, 255],
        corners: [(12.0, 12.0), (4.0, 4.0), (6.0, 6.0), (14.0, 14.0)],
        picture: None,
        symbol: None,
        symbol_direction: Direction::Ltr,
        text: "CC".into(),
        text_direction: Direction::Ltr,
        text_size: 16.0,
        text_weight: 600,
        text_node: 3,
    };
    let device_inks = Default::default();
    let inputs = |font_scale: f32| Inputs {
        device_inks: &device_inks,
        colors: BarColors::default(),
        dark: false,
        font_scale,
        width: 360.0,
        edge: 0.0,
        sides: (0.0, 0.0),
    };

    // 1. Disabled badge paints inside 38% opacity layer and large font scale stays bounded inside 36 dp.
    let top_disabled = Top {
        route: 1,
        heading: Some(2),
        direction: Direction::Ltr,
        title: "Home".into(),
        title_direction: Direction::Ltr,
        title_color: None,
        subtitle_node: None,
        subtitle: String::new(),
        subtitle_direction: Direction::Ltr,
        subtitle_color: None,
        up: false,
        leading: vec![Button {
            node: 3,
            title: "Account".into(),
            direction: Direction::Ltr,
            symbol: None,
            symbol_direction: Direction::Ltr,
            enabled: false,
            destructive: false,
            tint: None,
            badge: Some(badge.clone()),
            item_badge: None,
        }],
        trailing: vec![],
        scrolled: false,
    };
    let layout = Layout::top(&mut engine, &top_disabled, &inputs(2.0));
    let ops = Recorder::record_surface(1.0, |r| layout.paint(r, &mut engine, None));
    assert!(
        ops_kinds(&ops)
            .iter()
            .any(|&(i, k)| k == LAYER && ops[i + 1] == 0.38f32.to_bits()),
        "disabled badge paints inside 38% opacity LAYER"
    );
    let Item::Badge(drawn) = &layout.items[0] else {
        panic!("expected leading badge item");
    };
    let (p_text, _, _) = drawn.text.as_ref().expect("initial paragraph");
    assert!(
        p_text.height <= BADGE_SIZE,
        "2x font scale text height {} must fit inside {} dp badge",
        p_text.height,
        BADGE_SIZE
    );

    // 2. RTL moves the leading badge to the right edge while preserving physical
    // corner radii and physical internal object-position alignment.
    let mut pic_badge = badge;
    pic_badge.picture = Some(BadgePicture {
        bitmap: solid_bitmap(18, 36, [0x44, 0x55, 0x66, 255]),
        fit: ObjectFit::Contain,
        position: exact_kernel::object::Position::parse("left center").unwrap(),
        rendering: ImageRendering::Auto,
        env: exact_kernel::Env::default(),
    });
    let _ = bmp;
    let top_rtl = Top {
        direction: Direction::Rtl,
        leading: vec![Button {
            node: 3,
            title: "Account".into(),
            direction: Direction::Rtl,
            symbol: None,
            symbol_direction: Direction::Rtl,
            enabled: true,
            destructive: false,
            tint: None,
            badge: Some(pic_badge),
            item_badge: None,
        }],
        ..top_disabled
    };
    let rtl_layout = Layout::top(&mut engine, &top_rtl, &inputs(1.0));
    let target = rtl_layout.targets[0].rect;
    assert!(
        target.0 > 300.0,
        "RTL leading badge target mirrors to the right side: {:?}",
        target
    );
    let Item::Badge(rtl_drawn) = &rtl_layout.items[0] else {
        panic!("expected RTL badge item");
    };
    assert_eq!(
        rtl_drawn.shape.radii,
        [(12.0, 12.0), (4.0, 4.0), (6.0, 6.0), (14.0, 14.0)],
        "RTL preserves physical CSS border-*-radius corners"
    );
    let (_, img_dst, _) = rtl_drawn.picture.as_ref().expect("RTL picture");
    assert!(
        (img_dst.0 - rtl_drawn.shape.rect.0).abs() < 0.01 && img_dst.2 > 0.0,
        "RTL preserves physical object-position: left inside badge box: box={:?}, img={:?}",
        rtl_drawn.shape.rect,
        img_dst
    );

    // 3. Descendant color-scheme resolves fill/ink in the badge box's own scheme.
    let scheme_app =
        avatar_app(r##"                        text "DK" color="light-dark(#111111, #eeeeee)""##)
            .replace(
                r##"background-color="#2563eb""##,
                r##"color-scheme="dark" background-color="light-dark(#f0f0f0, #101010)""##,
            );
    let (mut p_scheme, _) = barred(&scheme_app);
    p_scheme.sync_bars();
    let scheme_badge = p_scheme.bar_plans().0.unwrap().leading[0]
        .badge
        .as_ref()
        .expect("descendant color-scheme badge");
    assert_eq!(scheme_badge.fill, [0x10, 0x10, 0x10, 255]);
    assert_eq!(scheme_badge.ink, [0xee, 0xee, 0xee, 255]);

    // 4. Existing plain symbol/text buttons produce no Badge items.
    let (mut p_plain, _) = barred(APP);
    p_plain.sync_bars();
    let plain_top = &p_plain.bars.top.as_ref().unwrap().layout;
    assert!(
        plain_top.items.iter().all(|i| !matches!(i, Item::Badge(_))),
        "ordinary header buttons must stay unchanged"
    );
}

#[test]
fn bottom_navigation_tabs_project_and_paint_dot_item_badges() {
    let source = r##"routes nav
  tab home "/"
  tab inbox "/inbox"
  tab alerts "/alerts"
  tab archive "/archive"
  tab updates "/updates"

component App
  view
    main navigationKey=`${top(nav).id}`
      column role="tabpanel" id="panel-home"
        text "Home"
      column role="tabpanel" id="panel-inbox"
        text "Inbox"
      column role="tabpanel" id="panel-alerts"
        text "Alerts"
      column role="tabpanel" id="panel-archive"
        text "Archive"
      column role="tabpanel" id="panel-updates"
        text "Updates"
      row role="tablist"
        button role="tab" aria-controls="panel-home" aria-selected=true
          image "symbol:home"
          text "Home"
          view width=8 height=8 border-radius=4 background-color="light-dark(transparent, #e11d48)"
        button role="tab" aria-controls="panel-inbox" aria-selected=false accent-color="#0088ff"
          image "symbol:person"
          text "Inbox"
          view width=8 height=8 border-radius=4 accent-color="#e11d48" background-color="AccentColor" aria-label="Unread"
        button role="tab" aria-controls="panel-alerts" aria-selected=false
          text "Alerts"
          view width=8 height=8 border-radius=4 color-scheme="dark" background-color="light-dark(#f0f0f0, #101010)"
        button role="tab" aria-controls="panel-archive" aria-selected=false disabled=true
          image "symbol:person"
          text "Archive"
          view width=8 height=8 border-radius=4 background-color="#22c55e"
        button role="tab" aria-controls="panel-updates" aria-selected=false
          image "symbol:person"
          text "Updates"
          view background-color="#e11d48"
            text "3"
"##;
    let (mut p, _) = barred(source);
    p.sync_bars();
    let bottom = p.bar_plans().1.expect("bottom bar plan");
    assert_eq!(bottom.tabs.len(), 5);
    // Transparent in light scheme is filtered out instead of emitting an invisible dot.
    assert!(bottom.tabs[0].item_badge.is_none());
    // Badge-local accent-color resolves on b.view, not the tab button's #0088ff.
    let inbox_dot = bottom.tabs[1]
        .item_badge
        .as_ref()
        .expect("dot item_badge projected on inbox tab");
    assert!(inbox_dot.text.is_none());
    assert_eq!(inbox_dot.label.as_deref(), Some("Unread"));
    assert_eq!(inbox_dot.fill, [0xe1, 0x1d, 0x48, 0xff]);
    // Label-only tab with badge-local color-scheme="dark" picks the dark branch.
    let alerts_dot = bottom.tabs[2]
        .item_badge
        .as_ref()
        .expect("dot item_badge projected on label-only alerts tab");
    assert_eq!(alerts_dot.fill, [0x10, 0x10, 0x10, 0xff]);
    // Disabled tab keeps its authored dot fill.
    let archive_dot = bottom.tabs[3]
        .item_badge
        .as_ref()
        .expect("dot item_badge projected on disabled tab");
    assert_eq!(archive_dot.fill, [0x22, 0xc5, 0x5e, 0xff]);
    let inbox_node = bottom.tabs[1].node;
    let alerts_node = bottom.tabs[2].node;
    // Text badge paints via Tab.badge while keeping Tab.item_badge metadata for accessibility.
    assert_eq!(bottom.tabs[4].badge.as_deref(), Some("3"));
    assert_eq!(
        bottom.tabs[4]
            .item_badge
            .as_ref()
            .and_then(|ib| ib.text.as_deref()),
        Some("3")
    );

    let layout = &p.bars.bottom.as_ref().expect("bottom layout").layout;
    for expected in [
        [0xe1, 0x1d, 0x48, 0xff],
        [0x10, 0x10, 0x10, 0xff],
        [0x22, 0xc5, 0x5e, 0xff],
    ] {
        assert!(
            layout.items.iter().any(|item| matches!(
                item,
                Item::BadgeDot(shape, color) if *color == expected && (shape.rect.2 - 6.0).abs() < 0.01
            )),
            "bottom NavigationBar paints 6 dp dot badge above content for {expected:?}"
        );
    }
    // Label-only dot sits past the trailing edge of the "Alerts" label instead of covering its text.
    let alerts_text = layout
        .texts()
        .into_iter()
        .find(|(n, _)| *n == alerts_node)
        .expect("alerts label rect")
        .1;
    let alerts_dot_rect = layout
        .items
        .iter()
        .find_map(|item| match item {
            Item::BadgeDot(shape, color) if *color == [0x10, 0x10, 0x10, 0xff] => Some(shape.rect),
            _ => None,
        })
        .expect("alerts dot rect");
    assert!(
        alerts_dot_rect.0 >= alerts_text.0 + alerts_text.2,
        "label-only dot clears label text: dot={alerts_dot_rect:?}, text={alerts_text:?}"
    );
    // Rasterize the bottom bar and verify the icon tab's dot paints on top of symbol/ripple layers.
    let mut raster = crate::raster::Raster::new();
    raster.begin(layout.size.0, layout.size.1, 1.0);
    layout.paint(&mut raster, &mut p.text.borrow_mut(), None);
    let pixmap = raster.finish().expect("rasterized bottom bar");
    let inbox_dot_rect = layout
        .items
        .iter()
        .find_map(|item| match item {
            Item::BadgeDot(shape, color) if *color == [0xe1, 0x1d, 0x48, 0xff] => Some(shape.rect),
            _ => None,
        })
        .expect("inbox dot rect");
    let px_x = (inbox_dot_rect.0 + inbox_dot_rect.2 / 2.0).floor() as u32;
    let px_y = (inbox_dot_rect.1 + inbox_dot_rect.3 / 2.0).floor() as u32;
    let dot_px = pixmap.pixel(px_x, px_y).expect("dot center pixel");
    assert_eq!(
        [dot_px.red(), dot_px.green(), dot_px.blue(), dot_px.alpha()],
        [0xe1, 0x1d, 0x48, 0xff],
        "dot badge paints on top of icon"
    );

    // Accessibility tree surfaces the dot badge's aria-label on unnamed tabs,
    // and preserves authored tab aria-label while exposing the badge as state (`value`).
    let (nodes, _, _) = p.access_tree();
    let inbox_ax = nodes
        .iter()
        .find(|n| n.role == crate::presenter::access::role::TAB && n.view == inbox_node)
        .expect("inbox tab accessibility node");
    assert_eq!(inbox_ax.name, "Inbox, Unread");

    let top_badge_src = APP.replace(
        r#"                    text "Home" role="heading" aria-level=1 flex=1 testId="home-title""#,
        r##"                    text "Home" role="heading" aria-level=1 flex=1 testId="home-title"
                    button press=share aria-label="Notifications"
                      image "symbol:bell"
                      view width=8 height=8 border-radius=4 background-color="#e11d48" aria-label="Unread""##,
    );
    let (mut p_top, _) = barred(&top_badge_src);
    p_top.sync_bars();
    let bell_btn_id = p_top.bar_plans().0.unwrap().trailing[0].node;
    let (top_nodes, _, _) = p_top.access_tree();
    let bell_ax = top_nodes
        .iter()
        .find(|n| n.role == crate::presenter::access::role::BUTTON && n.view == bell_btn_id)
        .expect("explicitly named top-bar button accessibility node");
    assert_eq!(bell_ax.name, "Notifications");
    assert_eq!(bell_ax.value, "Unread");

    let named_tab_src = r##"routes nav
  tab home "/"
  tab inbox "/inbox"
  tab mail "/mail"

component App
  view
    main navigationKey=`${top(nav).id}`
      column role="tabpanel" id="panel-home"
        text "Home"
      column role="tabpanel" id="panel-inbox"
        text "Inbox"
      column role="tabpanel" id="panel-mail"
        text "Mail"
      row role="tablist"
        button role="tab" aria-controls="panel-home" aria-selected=true
          image "symbol:home"
          text "Home"
        button role="tab" aria-controls="panel-inbox" aria-selected=false aria-label="Inbox"
          image "symbol:person"
          view width=8 height=8 border-radius=4 background-color="#e11d48" aria-label="Unread"
        button role="tab" aria-controls="panel-mail" aria-selected=false aria-label="Mail"
          image "symbol:mail"
          box background-color="#e11d48" border-radius=8 aria-label="3 unread"
            text "3"
"##;
    let (mut p_named, _) = barred(named_tab_src);
    p_named.sync_bars();
    let named_tab_id = p_named.bar_plans().1.unwrap().tabs[1].node;
    let mail_tab_id = p_named.bar_plans().1.unwrap().tabs[2].node;
    let (named_nodes, _, _) = p_named.access_tree();
    let named_ax = named_nodes
        .iter()
        .find(|n| n.role == crate::presenter::access::role::TAB && n.view == named_tab_id)
        .expect("explicitly named tab accessibility node");
    assert_eq!(named_ax.name, "Inbox");
    assert_eq!(named_ax.value, "Unread");
    let mail_ax = named_nodes
        .iter()
        .find(|n| n.role == crate::presenter::access::role::TAB && n.view == mail_tab_id)
        .expect("explicitly named text-badged tab accessibility node");
    assert_eq!(mail_ax.name, "Mail");
    assert_eq!(mail_ax.value, "3 unread");

    // RTL mirrors the 6 dp dot across the tab's horizontal center.
    let rtl_source = r##"routes nav
  tab home "/"
  tab inbox "/inbox"

component App
  view
    main navigationKey=`${top(nav).id}`
      column role="tabpanel" id="panel-home"
        text "Home"
      column role="tabpanel" id="panel-inbox"
        text "Inbox"
      row role="tablist" direction="rtl"
        button role="tab" aria-controls="panel-home" aria-selected=true
          image "symbol:home"
          text "Home"
        button role="tab" aria-controls="panel-inbox" aria-selected=false
          image "symbol:person"
          text "Inbox"
          view width=8 height=8 border-radius=4 background-color="#e11d48"
"##;
    let (mut p_rtl, _) = barred(rtl_source);
    p_rtl.sync_bars();
    let rtl_tab_id = p_rtl.bar_plans().1.unwrap().tabs[1].node;
    let rtl_bar = p_rtl.bars.bottom.as_ref().expect("rtl bottom bar");
    let tab_rect = rtl_bar
        .layout
        .targets
        .iter()
        .find(|t| t.what == crate::presenter::bars::What::Tab(rtl_tab_id))
        .expect("rtl inbox tab target")
        .rect;
    let dot_rect = rtl_bar
        .layout
        .items
        .iter()
        .find_map(|item| match item {
            Item::BadgeDot(shape, color)
                if *color == [0xe1, 0x1d, 0x48, 0xff] && (shape.rect.2 - 6.0).abs() < 0.01 =>
            {
                Some(shape.rect)
            }
            _ => None,
        })
        .expect("rtl dot rect");
    let tab_mid = tab_rect.0 + tab_rect.2 / 2.0;
    assert!(
        dot_rect.0 + dot_rect.2 / 2.0 < tab_mid,
        "RTL mirrors the dot to the left half of the tab: dot={dot_rect:?}, tab={tab_rect:?}"
    );

    // An unnamed tab with a text badge derives its title without repeating the badge count,
    // and a scheme-transparent text badge (`light-dark(transparent, #e11d48)`) suppresses
    // both painting and accessibility in the transparent scheme.
    let badge_edge_source = r##"routes nav
  tab updates "/"
  tab alerts "/alerts"
  tab inbox "/inbox"
  tab mentions "/mentions"

component App
  view
    main navigationKey=`${top(nav).id}`
      column role="tabpanel" id="panel-updates"
        text "Updates"
      column role="tabpanel" id="panel-alerts"
        text "Alerts"
      column role="tabpanel" id="panel-inbox"
        text "Inbox"
      column role="tabpanel" id="panel-mentions"
        text "Mentions"
      row role="tablist"
        button role="tab" aria-controls="panel-updates" aria-selected=true
          image "symbol:bell"
          text "Updates"
          view background-color="#e11d48" border-radius=8 padding="0 4"
            text "3"
        button role="tab" aria-controls="panel-alerts" aria-selected=false
          image "symbol:bell"
          text "Alerts"
          view background-color="light-dark(transparent, #e11d48)" border-radius=8 padding="0 4"
            text "7"
        button role="tab" aria-controls="panel-inbox" aria-selected=false title="Inbox"
          image "symbol:bell"
          view width=8 height=8 border-radius=4 background-color="light-dark(transparent, #e11d48)" aria-label="Unread"
        button role="tab" aria-controls="panel-mentions" aria-selected=false
          image "symbol:bell" aria-label="Mentions"
          view width=8 height=8 border-radius=4 background-color="light-dark(transparent, #e11d48)" aria-label="Unread"
"##;
    let (mut p_edge, _) = barred(badge_edge_source);
    p_edge.sync_bars();
    let (updates_node, alerts_node, inbox_node, mentions_node) = {
        let edge_bottom = p_edge.bar_plans().1.expect("edge bottom plan");
        assert_eq!(edge_bottom.tabs[0].label, "Updates");
        assert_eq!(edge_bottom.tabs[0].badge.as_deref(), Some("3"));
        assert_eq!(edge_bottom.tabs[1].label, "Alerts");
        assert_eq!(
            edge_bottom.tabs[1].badge, None,
            "transparent light-mode text badge does not paint a fallback error pill"
        );
        assert!(
            edge_bottom.tabs[1].item_badge.is_none(),
            "transparent light-mode text badge drops item_badge"
        );
        (
            edge_bottom.tabs[0].node,
            edge_bottom.tabs[1].node,
            edge_bottom.tabs[2].node,
            edge_bottom.tabs[3].node,
        )
    };
    let (edge_ax, _, _) = p_edge.access_tree();
    fn find_ax(
        nodes: &[crate::presenter::access::Node],
        view: ViewId,
    ) -> &crate::presenter::access::Node {
        nodes.iter().find(|n| n.view == view).unwrap()
    }
    let updates_ax = find_ax(&edge_ax, updates_node);
    assert_eq!(updates_ax.name, "Updates, 3");
    assert_eq!(updates_ax.value, "");
    let alerts_ax = find_ax(&edge_ax, alerts_node);
    assert_eq!(alerts_ax.name, "Alerts");
    assert_eq!(alerts_ax.value, "");
    let inbox_ax = find_ax(&edge_ax, inbox_node);
    assert_eq!(inbox_ax.name, "Inbox");
    assert_eq!(
        inbox_ax.hint, "",
        "title-named tab does not duplicate title into hint"
    );
    assert_eq!(find_ax(&edge_ax, mentions_node).name, "Mentions");

    // Switching to dark mode activates the light-dark badge for both painting and accessibility.
    p_edge.set_system_scheme(true);
    p_edge.sync_bars();
    let dark_alerts_node = {
        let dark_bottom = p_edge.bar_plans().1.expect("dark bottom plan");
        assert_eq!(dark_bottom.tabs[1].badge.as_deref(), Some("7"));
        assert!(dark_bottom.tabs[1].item_badge.is_some());
        dark_bottom.tabs[1].node
    };
    let (dark_ax, _, _) = p_edge.access_tree();
    let dark_alerts_ax = find_ax(&dark_ax, dark_alerts_node);
    assert_eq!(dark_alerts_ax.name, "Alerts, 7");
    assert_eq!(dark_alerts_ax.value, "");
    let dark_inbox_ax = find_ax(&dark_ax, inbox_node);
    assert_eq!(dark_inbox_ax.name, "Inbox, Unread");
    assert_eq!(dark_inbox_ax.hint, "");
    assert_eq!(find_ax(&dark_ax, mentions_node).name, "Mentions, Unread");

    // Unnamed top-bar buttons (text + aria-hidden sibling, title-named icon, and image aria-label
    // icon) keep their base names without badge bleed or duplicate `title` hints in light and dark mode.
    let top_edge_source = APP.replace(
        r#"                    text "Home" role="heading" aria-level=1 flex=1 testId="home-title""#,
        r##"                    text "Home" role="heading" aria-level=1 flex=1 testId="home-title"
                    button press=share
                      text "Decor" aria-hidden=true
                      text "Notifications"
                      view width=8 height=8 border-radius=4 background-color="light-dark(transparent, #e11d48)" aria-label="Unread"
                    button press=share title="Mail"
                      image "symbol:bell"
                      view width=8 height=8 border-radius=4 background-color="light-dark(transparent, #e11d48)" aria-label="Unread"
                    button press=share
                      image "symbol:bell" aria-label="Alerts"
                      view width=8 height=8 border-radius=4 background-color="light-dark(transparent, #e11d48)" aria-label="Unread"
                    button press=share
                      text "New"
                      text "Notifications"
                      view width=8 height=8 border-radius=4 background-color="#e11d48" aria-label="Unread"
                    button press=share
                      text "VisualOnly" aria-hidden=true"##,
    );
    let (mut p_top_edge, _) = barred(&top_edge_source);
    p_top_edge.sync_bars();
    let (notif_node, mail_node, img_node, multi_node, hidden_node) = {
        let top = p_top_edge.bar_plans().0.expect("top edge plan");
        assert!(top.trailing[0].item_badge.is_none());
        assert_eq!(
            top.trailing[0].title, "Notifications",
            "aria-hidden sibling text does not replace the visible button title"
        );
        assert!(top.trailing[1].item_badge.is_none());
        assert!(top.trailing[2].item_badge.is_none());
        assert_eq!(
            top.trailing[3].title, "New Notifications",
            "multiple visible texts stay concatenated when a badge is present"
        );
        assert_eq!(
            top.trailing[4].title, "VisualOnly",
            "bar button with sole aria-hidden text still paints its title"
        );
        (
            top.trailing[0].node,
            top.trailing[1].node,
            top.trailing[2].node,
            top.trailing[3].node,
            top.trailing[4].node,
        )
    };
    let (top_ax, _, _) = p_top_edge.access_tree();
    assert_eq!(find_ax(&top_ax, notif_node).name, "Notifications");
    let mail_ax = find_ax(&top_ax, mail_node);
    assert_eq!(mail_ax.name, "Mail");
    assert_eq!(
        mail_ax.hint, "",
        "title-named button does not duplicate title into hint"
    );
    assert_eq!(find_ax(&top_ax, img_node).name, "Alerts");
    assert_eq!(
        find_ax(&top_ax, multi_node).name,
        "New Notifications, Unread"
    );
    assert_eq!(
        find_ax(&top_ax, hidden_node).name,
        "VisualOnly",
        "empty access_name falls back to projected item title"
    );

    p_top_edge.set_system_scheme(true);
    p_top_edge.sync_bars();
    let (dark_top_ax, _, _) = p_top_edge.access_tree();
    assert_eq!(
        find_ax(&dark_top_ax, notif_node).name,
        "Notifications, Unread"
    );
    let dark_mail_ax = find_ax(&dark_top_ax, mail_node);
    assert_eq!(dark_mail_ax.name, "Mail, Unread");
    assert_eq!(dark_mail_ax.hint, "");
    assert_eq!(find_ax(&dark_top_ax, img_node).name, "Alerts, Unread");

    // Invisible badge boxes (transparent fill or opacity 0), aria-labelledby referencing the
    // badge, aria-hidden tabs, and in-page unprojected badged tabs all keep exact a11y semantics.
    let extra_source = APP
        .replace(
            r#"                    text "Home" role="heading" aria-level=1 flex=1 testId="home-title""#,
            r##"                    text "Home" role="heading" aria-level=1 flex=1 testId="home-title"
                    button press=share aria-labelledby="lbl-both badge-both" title="Home Unread"
                      text "Home" id="lbl-both"
                      view id="badge-both" width=8 height=8 border-radius=4 background-color="#e11d48" aria-label="Unread"
                    button press=share aria-labelledby="badge-only" title="Mail"
                      image "symbol:bell"
                      view id="badge-only" width=8 height=8 border-radius=4 background-color="#e11d48" aria-label="Unread"
                    button press=share aria-label="Alerts"
                      text "New"
                      text "Notifications"
                      view width=8 height=8 border-radius=4 background-color="#e11d48" aria-label="Unread"
                    button press=share
                      text ""
                      text "Messages"
                      view background-color="transparent"
                        text "9"
                    button press=share title="Mail, Unread"
                      text "Mail"
                      view width=8 height=8 border-radius=4 background-color="#e11d48" aria-label="Unread"
                    button press=share
                      text ""
                      text "Updates"
                      view background-color="#e11d48" border-radius=8 padding="0 4"
                        text "3"
                    button press=share id="self-lbl" aria-labelledby="self-lbl"
                      text "Home"
                      view width=8 height=8 border-radius=4 background-color="#e11d48" aria-label="Unread"
                    button press=share id="self-own" aria-label="Inbox" aria-labelledby="self-own"
                      text "Ignored"
                      view width=8 height=8 border-radius=4 background-color="#e11d48" aria-label="Unread""##,
        )
        .replace(
            r#"                    button press=open("/detail") testId="open" height=40"#,
            r##"                    button role="tab" aria-controls="panel-home" title="Inbox" height=40
                      image "symbol:bell"
                      view width=8 height=8 border-radius=4 background-color="#e11d48" aria-label="Unread"
                    button press=open("/detail") testId="open" height=40"##,
        )
        .replace(
            r##"        button role="tab" aria-controls="panel-home" aria-selected=(nav.tab == "home") press=pick("home") testId="tab-home" flex=1
          image "symbol:home"
          text "Home""##,
            r##"        button role="tab" aria-controls="panel-home" aria-selected=(nav.tab == "home") press=pick("home") testId="tab-home" flex=1
          image "symbol:home"
          text "Home"
          view width=8 height=8 border-radius=4 background-color="transparent" aria-label="Unread""##,
        )
        .replace(
            r##"        button role="tab" aria-controls="panel-other" aria-selected=(nav.tab == "other") press=pick("other") testId="tab-other" flex=1
          image "symbol:star"
          text "Other""##,
            r##"        button role="tab" aria-controls="panel-other" aria-selected=(nav.tab == "other") press=pick("other") testId="tab-other" flex=1
          image "symbol:star"
          text "Other"
          view width=8 height=8 border-radius=4 background-color="#e11d48" opacity=0 aria-label="Unread"
        button role="tab" aria-controls="panel-other" aria-selected=false aria-hidden=true press=pick("other") flex=1
          image "symbol:bell"
          text "Hidden"
          view width=8 height=8 border-radius=4 background-color="#e11d48" aria-label="Unread""##,
        );
    let (mut p_extra, _) = barred(&extra_source);
    p_extra.sync_bars();
    let (
        both_node,
        only_node,
        multi_aria_title,
        empty_first_title,
        empty_first_node,
        mail_full_node,
        empty_vis_title,
        empty_vis_badge,
        self_lbl_node,
        self_own_node,
        trans_tab,
        zero_tab,
        hidden_tab,
    ) = {
        let (top, bottom) = p_extra.bar_plans();
        let top = top.expect("extra top plan");
        let bottom = bottom.expect("extra bottom plan");
        (
            top.trailing[0].node,
            top.trailing[1].node,
            top.trailing[2].title.clone(),
            top.trailing[3].title.clone(),
            top.trailing[3].node,
            top.trailing[4].node,
            top.trailing[5].title.clone(),
            top.trailing[5]
                .item_badge
                .as_ref()
                .and_then(|b| b.text.clone()),
            top.trailing[6].node,
            top.trailing[7].node,
            bottom.tabs[0].node,
            bottom.tabs[1].node,
            bottom.tabs[2].node,
        )
    };
    assert_eq!(
        empty_vis_title, "Updates",
        "empty first text keeps later visible title beside visible badge"
    );
    assert_eq!(
        empty_vis_badge.as_deref(),
        Some("3"),
        "empty first text with later visible text keeps visible item badge"
    );
    assert_eq!(
        multi_aria_title, "New Notifications",
        "multi-text badged button keeps visible text over aria-label"
    );
    assert_eq!(
        empty_first_title, "Messages",
        "empty first text does not let transparent text badge leak into title"
    );
    let (extra_ax, _, _) = p_extra.access_tree();
    assert_eq!(
        find_ax(&extra_ax, empty_first_node).name,
        "Messages",
        "empty first text does not let transparent text badge leak into accessible name"
    );
    let mail_full_ax = find_ax(&extra_ax, mail_full_node);
    assert_eq!(mail_full_ax.name, "Mail, Unread");
    assert_eq!(
        mail_full_ax.hint, "",
        "title matching final badged accessible name does not duplicate into hint"
    );
    let both_ax = find_ax(&extra_ax, both_node);
    assert_eq!(both_ax.name, "Home Unread");
    assert_eq!(
        both_ax.value, "",
        "aria-labelledby referencing badge does not duplicate badge into value"
    );
    assert_eq!(
        both_ax.hint, "",
        "title matching aria-labelledby name does not duplicate into hint"
    );
    let only_ax = find_ax(&extra_ax, only_node);
    assert_eq!(only_ax.name, "Unread");
    assert_eq!(only_ax.value, "");
    assert_eq!(
        only_ax.hint, "Mail",
        "title differing from aria-labelledby badge stays in hint"
    );
    let self_lbl_ax = find_ax(&extra_ax, self_lbl_node);
    assert_eq!(self_lbl_ax.name, "Home Unread");
    assert_eq!(
        self_lbl_ax.value, "",
        "self-referencing aria-labelledby does not duplicate badge into value"
    );
    let self_own_ax = find_ax(&extra_ax, self_own_node);
    assert_eq!(self_own_ax.name, "Inbox");
    assert_eq!(
        self_own_ax.value, "Unread",
        "self-referencing aria-labelledby with aria-label preserves badge state in value"
    );
    assert_eq!(
        find_ax(&extra_ax, trans_tab).name,
        "Home",
        "transparent dot badge does not leak aria-label into tab name"
    );
    assert_eq!(
        find_ax(&extra_ax, zero_tab).name,
        "Other",
        "opacity-0 dot badge does not leak aria-label into tab name"
    );
    assert!(
        extra_ax.iter().all(|n| n.view != hidden_tab),
        "aria-hidden bar tab is omitted from accessibility tree"
    );
    let in_page_tab = extra_ax
        .iter()
        .find(|n| n.name == "Unread" && n.view != only_node)
        .expect("unprojected in-page tab emitted");
    assert_eq!(
        in_page_tab.hint, "Inbox",
        "unprojected in-page badged tab keeps its title hint"
    );
}
