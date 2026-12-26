use crate::Build;
use exact_module_schema::local::shader::PACKAGE_ID;
use std::fs;

const FOG: &str = "struct Uniforms { time: f32, level: f32, tint: vec3f }
@group(0) @binding(0) var<uniform> u: Uniforms;
@fragment fn main() -> @location(0) vec4f { return vec4f(u.tint * u.level, u.time); }
";

/// Build one shader canvas, on line 6 of the app, and return its first finding.
fn finding(args: &str, wgsl: &str) -> Option<exact_diag::Diagnostic> {
    let temp = tempfile::tempdir().unwrap();
    let app = temp.path().join("app");
    fs::create_dir_all(app.join("assets")).unwrap();
    fs::write(app.join("assets/fog.wgsl"), wgsl).unwrap();
    fs::write(
        app.join("app.json"),
        format!(r#"{{"name":"Fog","app":{{"id":"dev.exact.fog","name":"Fog"}},"packages":["{PACKAGE_ID}"]}}"#),
    )
    .unwrap();
    fs::write(
        app.join("app.contract"),
        format!("use shader from \"{PACKAGE_ID}\"\ncomponent App:\n  state level = 1\n  view:\n    column:\n      canvas surface=shader(src=\"assets/fog.wgsl\"{args}) height=80\n"),
    )
    .unwrap();
    let built = crate::build(&Build {
        app,
        out: temp.path().join("out"),
        development: false,
        fragment: None,
    });
    built.findings.into_iter().next()
}

#[test]
fn a_shaders_uniforms_are_held_to_the_canvas_arguments_at_its_line() {
    assert!(finding(", level=level, tint=[1, 0.5, 0]", FOG).is_none());
    let second = format!("{FOG}@fragment fn other() -> @location(0) vec4f {{ return vec4f(); }}");
    let all = ", level=1, tint=[1, 1, 1]";
    for (args, wgsl, expected) in [
        (", level=1", FOG, "declares the uniform `tint`: write `tint=…`"),
        (", level=1, tint=[1, 1]", FOG, "`tint` takes a list of 3 numbers"),
        (", level=\"high\", tint=[1, 1, 1]", FOG, "`level` takes a number"),
        (", level=1, tint=[1, 1, 1], haze=1", FOG, "has no uniform `haze`; its uniforms are: time, level, tint"),
        (", level=1, tint=[1, 1, 1], time=1", FOG, "`time` is filled in by the canvas"),
        (all, &second, "assets/fog.wgsl:4:14: expected one @fragment entry and no other; found `main`, `other`"),
        (all, "nonsense", "assets/fog.wgsl:1:1:"),
    ] {
        let finding = finding(args, wgsl).expect(expected);
        assert!(finding.message.contains(expected), "{expected}: {finding:?}");
        let range = finding.range.expect("a place in the app");
        assert!(range.file.ends_with("app.contract"), "{range:?}");
        assert_eq!(range.line, 6, "{expected}");
    }
}
