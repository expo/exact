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
        source.replace(
            "color=\"light-dark(#d52052, #ff85ad)\"",
            "text-shadow=\"1px 1px #fff\"",
        ),
    ] {
        let (app, p) = compile_ios_plan(&s);
        let errors = admit_ios_plan(&p, app.path(), false).unwrap_err();
        assert!(
            errors.iter().any(|e| e.message.contains("decorations")),
            "{errors:?}"
        );
    }
}
