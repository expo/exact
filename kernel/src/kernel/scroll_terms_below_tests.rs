//! Reach where a box lies at the band's inner side (LLP 1123 D13): a box laid out against the
//! inner side of the area that reaches it meets that area, and one that only lies at the inner side
//! of a band an ancestor covers, below what that ancestor lays out in the band, does not.
use super::*;

/// A macOS window's title bar and toolbar over its full-size content: the session's band.
const TITLE_BAR: [f32; 4] = [52.0, 0.0, 0.0, 0.0];

/// A page covering the session view under `band`: its root 1 an 800 by 600 flex column with
/// `root`'s rows, holding `held`, each `(id, rows)`, and `nested`, each `(parent, id, rows)` under
/// a box `held` makes. Frames are in the viewport.
fn covered(
    band: [f32; 4],
    root: &[(StyleId, &'static str)],
    held: &[(ViewId, Rows)],
    nested: &[(ViewId, ViewId, Rows)],
) -> Kernel {
    let mut k = Kernel::with_monospace();
    let mut ops = create(1..=1);
    for (id, _) in held {
        ops.extend(create(*id..=*id));
    }
    for (_, id, _) in nested {
        ops.extend(create(*id..=*id));
    }
    let mut own = vec![
        (StyleId::Display, "flex"),
        (StyleId::FlexDirection, "column"),
        (StyleId::Height, "600"),
    ];
    own.extend_from_slice(root);
    ops.push(style(1, vec![], &own));
    for (id, rows) in held {
        ops.push(style(*id, vec![], rows));
    }
    for (_, id, rows) in nested {
        ops.push(style(*id, vec![], rows));
    }
    ops.push(children(
        1,
        &held.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
    ));
    for (parent, _) in held {
        let under: Vec<ViewId> = nested
            .iter()
            .filter(|(p, _, _)| p == parent)
            .map(|(_, id, _)| *id)
            .collect();
        if !under.is_empty() {
            ops.push(children(*parent, &under));
        }
    }
    ops.push(Op::AttachRoot { id: 1 });
    k.apply(0, 1, &ops).unwrap();
    let update = crate::kernel::SessionUpdate {
        band,
        ..Default::default()
    };
    k.update_session(update).unwrap();
    k.compute_layout(1, Offer::definite(800.0, 600.0)).unwrap();
    k
}

fn header(height: &'static str) -> Rows {
    vec![
        (StyleId::Height, height),
        (StyleId::FlexShrink, "0"),
        (StyleId::BackgroundColor, "#ffffff"),
    ]
}

#[test]
fn a_scroller_below_a_header_that_fills_the_band_reaches_nothing() {
    // The header 2 fills the 52-point band the page covers; the list 3 starts at the band's inner
    // side, below the header, not at the window's top: it reaches nothing and the band lies over
    // none of it
    let k = covered(
        TITLE_BAR,
        &[],
        &[(2, header("52")), (3, scroller(&[]))],
        &[],
    );
    assert_eq!(frame(&k, 3), (0.0, 52.0, 800.0, 548.0));
    assert_eq!(terms(&k, 3).reach, [0.0; 4]);
    assert_eq!(k.scroll_band(k.arena.key(slot(&k, 3))), Some([0.0; 4]));
    // The header, at the window's top, reaches nothing past its box either: it lies in the band
    assert_eq!(box_reach(&k, 2), Some([0.0; 4]));
}

#[test]
fn a_scroller_at_the_windows_top_or_inside_the_band_still_reaches_it() {
    // With no header the list lies at the window's top, its box already in the whole band, which
    // lies over its top; below a header shorter than the band its edge lies inside the band, which
    // it reaches to its outer side
    let k = covered(TITLE_BAR, &[], &[(3, scroller(&[]))], &[]);
    assert_eq!(terms(&k, 3).reach, [0.0; 4]);
    assert_eq!(k.scroll_band(k.arena.key(slot(&k, 3))), Some(TITLE_BAR));
    let k = covered(
        TITLE_BAR,
        &[],
        &[(2, header("40")), (3, scroller(&[]))],
        &[],
    );
    assert_eq!(terms(&k, 3).reach, [40.0, 0.0, 0.0, 0.0]);
}

#[test]
fn a_box_below_a_bar_or_beside_a_column_that_fills_a_band_reaches_nothing_there() {
    // A 20-point bottom band filled by a footer and a 30-point left one by a column beside the
    // list: the list meets each band's inner side only, past boxes laid out in it, and so does a
    // plain fill in the list's place
    let band = [0.0, 0.0, 20.0, 30.0];
    let row = vec![
        (StyleId::Display, "flex"),
        (StyleId::FlexGrow, "1"),
        (StyleId::FlexDirection, "row"),
    ];
    let side = vec![(StyleId::Width, "30"), (StyleId::FlexShrink, "0")];
    let fill = vec![
        (StyleId::FlexGrow, "1"),
        (StyleId::BackgroundColor, "#336699"),
    ];
    for (id, rows) in [(4, scroller(&[])), (4, fill)] {
        let k = covered(
            band,
            &[],
            &[(2, row.clone()), (3, header("20"))],
            &[(2, 5, side.clone()), (2, id, rows)],
        );
        assert_eq!(frame(&k, 4), (30.0, 0.0, 770.0, 580.0));
        let reach = match k.scroll_terms(k.arena.key(slot(&k, 4))) {
            Some(t) => t.reach,
            None => box_reach(&k, 4).unwrap(),
        };
        assert_eq!(reach, [0.0; 4]);
    }
}

#[test]
fn a_reservation_below_a_header_in_the_band_starts_an_area_apart() {
    // 4 adds 20 on its top below the 52-point header: it does not join the band it lies below, so
    // the list it holds reaches its padding edge, 20 up, not the window's top
    let reserving = vec![
        (StyleId::AdditionalSafeAreaTop, "20"),
        (StyleId::FlexGrow, "1"),
        (StyleId::Display, "flex"),
        (StyleId::FlexDirection, "column"),
    ];
    let k = covered(
        TITLE_BAR,
        &[],
        &[(2, header("52")), (4, reserving)],
        &[(4, 3, scroller(&[]))],
    );
    assert_eq!(frame(&k, 3).1, 72.0);
    let t = terms(&k, 3);
    assert_eq!((t.reach[0], t.reserved[0]), (20.0, Some(20.0)));
}

#[test]
fn a_scroller_in_a_box_that_takes_the_band_and_pads_clear_of_it_reaches_nothing() {
    // In a route that clears its band, 6 takes the band on its top and pads its content clear of
    // it by the inset it reads; the list at its padding edge lies below what 6 paints in the band
    let rows = column(&[
        (StyleId::SafeAreaIgnore, "container top"),
        (StyleId::PaddingTop, "var(--exact-safe-area-inset-top)"),
    ]);
    let k = owner_with(
        Some(BAND),
        &[],
        &[(6, rows)],
        &[(6, 4, scroller(&[]))],
        &[],
        None,
    );
    assert_eq!(frame(&k, 4).1, 47.0);
    assert_eq!(terms(&k, 4).reach, [0.0, 0.0, 34.0, 0.0]);
}
