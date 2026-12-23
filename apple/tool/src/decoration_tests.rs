use super::*;

#[test]
fn decorations_require_a_controlled_plain_textarea_and_a_linked_reader() {
    let source = include_str!("../tests/fields/decorations.contract");
    let (app, plan) = compile_ios_plan(source);
    admit_ios_plan(&plan, app.path(), false).unwrap();
    for host in [
        exact_core_plan::AdmissionHost::AppKit,
        exact_core_plan::AdmissionHost::AndroidCanvas,
        exact_core_plan::AdmissionHost::Portable,
    ] {
        let result = link::DYNAMIC.admit_on(host, &plan, |_, _| {}).unwrap();
        assert!(result.missing.contains_key("prop.decorations"));
    }
    for s in [
        source.replace(" input=typed", ""),
        source.replace(" value=note", ""),
        source.replace("color=\"mention-ink\"", "text-shadow=\"1px 1px #fff\""),
    ] {
        let (app, p) = compile_ios_plan(&s);
        let errors = admit_ios_plan(&p, app.path(), false).unwrap_err();
        assert!(
            errors.iter().any(|e| e.message.contains("decorations")),
            "{errors:?}"
        );
    }
}

#[test]
fn decorations_resolve_the_plans_colours() {
    let source = include_str!("../tests/fields/decorations.contract");
    for (name, pair) in [
        ("color(display-p3 1 0 0)", [0xff0000ff, 0xff0000ff]),
        (
            "-exact-platform-color(ios labelColor, #112233)",
            [0x112233ff, 0x112233ff],
        ),
        ("mention-ink", [0xd52052ff, 0xff85adff]),
    ] {
        let src = source.replace("\"mention-ink\"", &format!("{name:?}"));
        let (_, plan) = compile_ios_plan(&src);
        let links = link::emit_uikit(&plan, false, false, true, false).unwrap();
        let [light, dark]: [u32; 2] = pair;
        assert!(
            links.contains(&format!("\"mention\") => Some([1, {light}, {dark}, 0, 0])")),
            "{name}"
        );
    }
}
