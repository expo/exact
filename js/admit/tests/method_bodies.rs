//! A package may read a host global inside any function, also where the token scan sees none.
use exact_js_admit::*;

fn admit(src: &str, origin: ModuleOrigin) -> AdmissionReport {
    admit_source(src, origin, GrantedCapabilities::default())
}

#[test]
fn a_method_of_a_package_traps_as_a_function_does() {
    for global in [
        "window.name",
        "Date.now()",
        "Math.random()",
        "setTimeout(f)",
    ] {
        for shape in [
            "export class A { m() { return READ; } }",
            "export class A { static async *m(a, b = 1) { if (a) { yield READ; } } }",
            "export class A { constructor() { this.now = READ; } }",
            "export class A { get now() { return READ; } }",
            "export class A { #m() { return READ; } }",
            "export class A { class() { return READ; } }",
            "export class A { f = () => READ; }",
            "export const a = { with() { return READ; }, get process() { return READ; } };",
            "export const a = { class: 1 }; export function g() { return READ; }",
            "export const a = b.class; export function g() { return READ; }",
            "export const a = () => READ;",
        ] {
            let src = shape.replace("READ", global);
            let report = admit(&src, ModuleOrigin::NodeModules);
            assert!(report.passed_after_trap_rewrite(), "{src}: {report:?}");
            assert!(!report.admitted_traps.is_empty(), "{src}");
            let (out, _) =
                admit_and_rewrite_traps(&src, ModuleOrigin::NodeModules, Default::default())
                    .unwrap();
            assert!(out.contains("throw new ReferenceError"), "{out}");
            assert!(!admit(&src, ModuleOrigin::AppAuthored).passed(), "{src}");
        }
    }
}

#[test]
fn code_of_a_package_that_runs_as_it_loads_stays_refused() {
    for src in [
        "class A { static now = window.name; }",
        "class A { static { window.name; } }",
        "class A { static { if (a) { window.name; } } }",
        "class A { [window.name]() { return 1; } }",
        "class A { m(a = window.name) { return a; } }",
        "class A extends window.Base { m() { return 1; } }",
        "const a = { m() { return 1; }, now: window.name };",
        "const a = b.class; { if (a) { window.name; } }",
        "const a = { m() { return 1; } }; if (a) { window.name; }",
        "switch (a) { case 1: { if (b) { window.name; } } }",
        // An assignment to a global has no place for a throw.
        "class A { m() { window = 1; } }",
        "class A { m() { return [...window]; } }",
    ] {
        let report = admit(src, ModuleOrigin::NodeModules);
        let refused: Vec<_> = report.findings.iter().map(|f| &f.symbol).collect();
        assert_eq!(refused, ["window"], "{src}");
        assert!(report.admitted_traps.is_empty(), "{src}");
    }
}
