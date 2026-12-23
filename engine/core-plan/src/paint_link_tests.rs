use super::*;

#[test]
fn linking_root_corners_leaves_unmounted_paint_cold() {
    use crate::{vocab::StyleId, DYNAMIC};
    use exact_plan::builder::PlanBuilder;

    for (length, relative) in [("1rem", true), ("8px", false)] {
        let mut builder = PlanBuilder::new(1, 1);
        builder.theme_token("radius", "", length, 1, &[]);
        let corner = BindingsRow {
            kind: BindingKind::Style,
            id: StyleId::BorderRadiusTopLeft as u16,
            expr: builder.constant(&Value::str("radius")),
            written: true,
        };
        for i in 0..512 {
            builder.node(0, None, None, i, &[corner], &[], None);
        }
        let plan = builder.finish().unwrap();
        let unit = DYNAMIC.styles.unwrap();
        let rows =
            prepare::<true, true, { crate::ROOT_FONT }>(&plan, unit.parse, None, None).unwrap();
        let mut core = CoreSession::new(1);
        let work = crate::state::work_tests::allocation_work(|| {
            if let Some(link) = rows.link_body {
                link(&rows, &plan, &mut core, &[]);
            }
        });
        eprintln!("{length} root paint link (allocations, bytes) {work:?}");
        assert!(
            work.0 < 64,
            "{length} root paint link allocated {} times",
            work.0
        );
        assert_eq!(rows.link_body.is_some(), relative);
        assert_eq!(rows.reads_body(&plan, 511), relative);
        assert!(rows.cache.borrow().pages.is_empty());
        assert_eq!(rows.ops.len.get(), 0);
        rows.warm(&plan, &[NodesId(511)]);
        assert_eq!(rows.reads_body(&plan, 511), relative);
    }
}

#[test]
fn optional_colour_scheme_links_only_the_closed_pair() {
    use crate::{paint, vocab::StyleId, BindingKey, DYNAMIC};
    let plan = |source| Plan::decode(&contract::compile(source).unwrap().encode()).unwrap();
    let source = r#"component App:
  state ink: string? = none
  view:
    text "Open" color-scheme=(match ink { case some(value) => none, case none => "dark" })
"#;
    let p = plan(source);
    let emit = |p: &Plan| exact_core_link::emit_uikit(p, false, false, true, true);
    let links = emit(&p).unwrap();
    let binding = p
        .bindings
        .iter()
        .find(|b| b.is_style(StyleId::ColorScheme))
        .unwrap();
    let selected = paint::bound_with::<{ paint::OPTIONAL_SCHEME }>();
    let binds = |unit: &paint::PaintUnit| {
        unit.bind.unwrap()(&p, &binding, DYNAMIC.styles.unwrap().parse, None).is_some()
    };
    assert!(links.contains(&format!(
        "paint::bound_with::<{}>()",
        paint::OPTIONAL_SCHEME
    )));
    assert!(binds(&selected));
    assert!(!binds(&paint::BOUND));
    let open = plan(&source.replace("=> none", "=> value"));
    assert!(emit(&open).unwrap_err().contains("color-scheme"));
}
