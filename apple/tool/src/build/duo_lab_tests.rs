//! Duo Lab's data comes from its `app.rs`, fixed at build time.
use super::*;

#[test]
fn duo_lab_keeps_live_viewports_after_loading_fixed_answers() {
    let dir = root().join("apps/duo-lab");
    let source = dir.join("app.contract");
    let (plan, map) = origin::compile(&source, origin::Target::Standalone(&dir, false), |errors| {
        contract::format_compile_errors(&errors).into()
    })
    .unwrap();
    let names = exact_core_plan::app_sources(&plan);
    assert!(names.is_empty(), "still needs app sources: {names:?}");
    assert!(plan
        .resources
        .iter()
        .any(|r| plan.str(r.source) == "exactViewport"));
    for source in ["exactGeometry", "exactNativeChain"] {
        let reading = plan
            .resources
            .iter()
            .find(|r| plan.str(r.source) == source)
            .unwrap();
        assert_eq!(reading.initial.len, 0, "{source}");
        assert_eq!(reading.initial_args.len, 0, "{source}");
    }
    for name in ["items", "rows", "doc", "feed", "keyboardRows"] {
        assert!(
            plan.derives.iter().any(|row| plan.str(row.name) == name),
            "{name}"
        );
    }
    assert!(app_bytecode::resolve(&dir, &plan, &map, false, false)
        .unwrap()
        .is_none());
}

#[test]
fn ios_does_not_fix_impure_or_competing_duo_lab_answers() {
    let dir = root().join("apps/duo-lab");
    let contract::PortCompiled::Ordinary(plan, _) =
        contract::compile_path_ported_for_target(&dir.join("app.contract"), "ios").unwrap()
    else {
        panic!("expected ordinary Duo Lab plan");
    };
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("duo-lab");
    resident::copy(&dir, &app).unwrap();
    let app = app.as_path();
    let fixed = origin::fixed_answers(app, plan.clone()).unwrap();
    assert!(exact_core_plan::app_sources(&fixed).is_empty());
    // Stateful app.rs is not silently fixed at build time; its sources remain live.
    let original = fs::read_to_string(app.join("app.rs")).unwrap();
    let stateful = original
        .replace(
            "struct DuoData;",
            "struct DuoData {\n    n: std::cell::Cell<u32>,\n}",
        )
        .replace(
            "Ok((0..40).map(|id| KeyboardRow { id: id as f64 }).collect())",
            "{ let v = self.n.get(); self.n.set(v + 1); Ok(vec![KeyboardRow { id: f64::from(v) }].into()) }",
        );
    fs::write(app.join("app.rs"), stateful).unwrap();
    let unfolded = origin::fixed_answers(app, plan.clone()).unwrap();
    assert!(
        !exact_core_plan::app_sources(&unfolded).is_empty(),
        "stateful app.rs must not be silently fixed at build time"
    );
    fs::write(app.join("app.rs"), &original).unwrap();
    // Overlapping app.ts export is left unfolded and refused by iOS app-code admission.
    fs::write(
        app.join("app.ts"),
        "export function items() { return []; }\n",
    )
    .unwrap();
    let unfolded = origin::fixed_answers(app, plan.clone()).unwrap();
    assert!(!exact_core_plan::app_sources(&unfolded).is_empty());
    let manifest = contract::Manifest::read(app).unwrap();
    let err = app_code::check_ios(app, &plan, &manifest, false, false).unwrap_err();
    assert!(err.contains("items"), "{err}");
}

#[test]
fn duo_lab_validates_arrangement_menus_when_the_guard_can_select_them() {
    let dir = root().join("apps/duo-lab");
    let contract::PortCompiled::Ordinary(live, _) =
        contract::compile_path_ported_for_target(&dir.join("app.contract"), "ios").unwrap()
    else {
        panic!("expected ordinary Duo Lab plan");
    };
    crate::admit::admit_ios_plan(&live, &dir, false).unwrap();
    let fixed = origin::fixed_answers(&dir, live).unwrap();
    crate::admit::admit_ios_plan(&fixed, &dir, false).unwrap();
    // A fixed data snapshot cannot disable a live capability guard.
    let mut broken = fixed.clone();
    let groups = fixed
        .nodes
        .iter()
        .filter(|n| {
            n.bindings.iter().any(|i| {
                let b = fixed.binding(i);
                b.kind == exact_plan::BindingKind::Style
                    && b.id == exact_schema::StyleId::PositionArea as u16
            })
        })
        .map(|n| {
            n.bindings
                .iter()
                .find(|&i| {
                    let b = fixed.binding(i);
                    b.kind == exact_plan::BindingKind::Prop
                        && b.id == exact_schema::PropId::Id as u16
                })
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(groups.len(), 4);
    broken.bindings.to_mut()[groups[0].0 as usize].expr = fixed.binding(groups[1]).expr;
    let errors = crate::admit::admit_ios_plan(&broken, &dir, false).unwrap_err();
    for expected in ["position-area", "menuitemradio", "popover"] {
        assert!(
            errors.iter().any(|e| e.message.contains(expected)),
            "{expected}"
        );
    }
    // The same malformed target in a provably inactive arm is harmless.
    let group = fixed
        .nodes
        .iter()
        .find(|n| n.bindings.iter().any(|i| i == groups[0]))
        .unwrap();
    let region = fixed.region(fixed.arm(group.arm.unwrap()).region);
    let mut builder = exact_plan::builder::PlanBuilder::from_plan(broken);
    let ty = builder.primitive(exact_plan::TypeKind::Bool);
    let body = builder.constant(&exact_plan::Value::Bool(false));
    let guard = builder.derive("#app-data-guard-false", ty, body);
    let mut asm = exact_plan::asm::Asm::new();
    asm.load_derive(guard);
    let code = builder.code(asm);
    let mut inactive = builder.finish().unwrap();
    for row in &mut inactive.regions {
        if fixed.code(row.subject) == fixed.code(region.subject) {
            row.subject = code;
        }
    }
    inactive.validate().unwrap();
    crate::admit::admit_ios_plan(&inactive, &dir, false).unwrap();
}
