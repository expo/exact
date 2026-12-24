use super::{compile, ActionsId};
use exact_core::{layout_seam::Constraints, style_ir::StyleValue, SlotId};
use exact_core_plan::{Declaration, Links, PlanRef, Session, StyleColumn, StyleUnit};
use exact_plan::builder::PlanBuilder;

fn line_height(session: &Session, id: SlotId) -> f32 {
    let style = session.core().computed_style(id).unwrap();
    let font = style.text.size(style.font_size);
    style.text.start.line_height(font).unwrap()
}

#[test]
fn direct_line_height_choices_follow_only_committed_design_edits() {
    const LINKS: Links = exact_core_link::dynamic(StyleColumn::Web);
    // Refuse the second node's publication after the first has taken the new factor.
    const REFUSE_SECOND: Links = Links {
        styles: Some(&StyleUnit {
            parse: |plan, binding, value| {
                if value.as_str() == Some("24px") {
                    Some(Declaration::Set(StyleValue::Length(-1)))
                } else {
                    (LINKS.styles.unwrap().parse)(plan, binding, value)
                }
            },
            ..*LINKS.styles.unwrap()
        }),
        ..LINKS
    };
    let base = compile(
        r#"component App:
  state tall = true
  action toggle:
    tall = !tall
  view:
    column:
      text "Choice" testId="choice" font-size=20 line-height=(tall ? "normal" : "20px")
      text "Other" line-height=(tall ? "24px" : "22px")
"#,
    );
    let design = |factor| {
        let mut builder = PlanBuilder::from_plan(base.clone());
        builder.theme_token("normal", "", factor, 2, &[]);
        builder.finish().unwrap()
    };
    let bounds = Constraints::new(320 * 64, 640 * 64);
    let mut session = exact_core_link::boot(&design("1.5"), 7, bounds, StyleColumn::Web).unwrap();
    let root = session.reader().node_at(0).unwrap().id;
    let node = session.target("choice").unwrap();
    let height = |session: &Session| line_height(session, node);
    let toggle = |session: &mut Session| session.action(ActionsId(0), &[]).unwrap();
    assert_eq!(height(&session), 30.);
    session
        .replace_design_plan(PlanRef::new(design("2")), LINKS, &[root])
        .unwrap();
    assert_eq!(height(&session), 40.);
    toggle(&mut session);
    assert_eq!(height(&session), 20.);
    toggle(&mut session);
    assert_eq!(height(&session), 40.);

    let revision = session.take_revision().unwrap();
    session.acknowledge(revision.epoch).unwrap();
    let error = session
        .replace_design_plan(PlanRef::new(design("3")), REFUSE_SECOND, &[root])
        .unwrap_err();
    assert!(error.starts_with("replace_design_plan refused:"), "{error}");
    assert!(session.take_revision().is_none());
    assert_eq!(height(&session), 40.);
    toggle(&mut session);
    toggle(&mut session);
    assert_eq!(height(&session), 40.);

    // The replacement must update the unselected branch too.
    toggle(&mut session);
    session
        .replace_design_plan(PlanRef::new(design("1.25")), LINKS, &[root])
        .unwrap();
    assert_eq!(height(&session), 20.);
    toggle(&mut session);
    assert_eq!(height(&session), 25.);
}

#[test]
fn design_edits_follow_keyed_heights_and_borders_after_a_list_change() {
    check_row_styles(StyleColumn::Web, "20 : 18", [40., 20., 36.]);
    check_row_styles(StyleColumn::Web, r#""20px" : "18px""#, [40., 20., 36.]);
    check_row_styles(StyleColumn::Ios, "large : small", [46., 20., 34.]);
}

fn check_row_styles(column: StyleColumn, sizes: &str, edited: [f32; 3]) {
    let design = |factor| {
        let (large, small, edge) = if factor == "2" {
            ("23px", "17px", "4px")
        } else {
            ("20px", "18px", "2px")
        };
        let plan = compile(&format!(
            r##"theme:
  edge = "{edge}"
component App:
  state rows = ["a", "20px", "normal"]
  state large = "label.large"
  state small = "label.small"
  state leading = "normal"
  action change:
    rows = ["normal", "24px", "a"]
    leading = "22px"
  view:
    column:
      for h in rows key=h:
        text "Item" line-height=(h == "a" ? leading : h) font-size=(h == "a" ? {sizes}) border-top-color="#334455" border-top-style="solid" border-top-width=(h == "a" ? "edge" : "1px")
"##
        ));
        let mut builder = PlanBuilder::from_plan(plan);
        builder.theme_token("normal", "", factor, 2, &[]);
        // Exercise the session’s indexed lookup with names out of declaration order.
        for i in (0..15).rev() {
            builder.theme_token(&format!("extra.{i}"), "", "10px", 1, &[]);
        }
        builder.theme_token("label.large", "", large, 1, &[]);
        builder.theme_token("label.small", "", small, 1, &[]);
        builder.finish().unwrap()
    };
    let bounds = Constraints::new(320 * 64, 640 * 64);
    let mut session = exact_core_link::boot(&design("1.5"), 7, bounds, column).unwrap();
    let root = session.reader().node_at(0).unwrap().id;
    let rows =
        |session: &Session| [0, 1, 2].map(|i| session.reader().child_order(root).get(i).unwrap());
    let ordered = rows(&session);
    let widths =
        |s: &Session| rows(s).map(|id| s.core().computed_style(id).unwrap().painted_border()[0]);
    let heights = |session: &Session| rows(session).map(|id| line_height(session, id));
    let edit = |session: &mut Session, factor| {
        session
            .replace_design_plan(
                PlanRef::new(design(factor)),
                exact_core_link::dynamic(column),
                &[root],
            )
            .unwrap();
    };
    assert_eq!(heights(&session), [30., 20., 27.]);
    assert_eq!(widths(&session), [2., 1., 1.]);
    edit(&mut session, "2");
    assert_eq!(heights(&session), edited);
    assert_eq!(widths(&session), [4., 1., 1.]);
    session.action(ActionsId(0), &[]).unwrap();
    let reordered = rows(&session);
    assert_eq!([reordered[0], reordered[2]], [ordered[2], ordered[0]]);
    assert_ne!(reordered[1], ordered[1]);
    assert_eq!(heights(&session), [edited[2], 24., 22.]);
    assert_eq!(widths(&session), [1., 1., 4.]);
    edit(&mut session, "1.5");
    assert_eq!(rows(&session), reordered);
    assert_eq!(heights(&session), [27., 24., 22.]);
    assert_eq!(widths(&session), [1., 1., 2.]);
}
