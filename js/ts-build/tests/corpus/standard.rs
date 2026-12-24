use super::{resolve_tools_or_skip, with_source};

#[test]
fn standard_package_imports_are_typed_and_leave_types_out_of_the_bundle() {
    use exact_js_ts_build::build_with_hoisted_packages;
    use std::fs;
    if resolve_tools_or_skip("standard_package_imports").is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    // The toolchain's declaration wins over an installed copy.
    let installed = dir.path().join("node_modules/@exact/location");
    fs::create_dir_all(&installed).unwrap();
    fs::write(
        installed.join("index.ts"),
        "export function getCurrentPosition(){throw new Error('wrong')}",
    )
    .unwrap();
    let source = |body: &str| {
        format!(
            r#"
import {{ getCurrentPosition, type GeolocationResult }} from "@exact/location";
export async function countLetters(text: string): Promise<number> {{
  {body}
}}
"#
        )
    };
    let call = "const p: GeolocationResult = await getCurrentPosition();
  return p.status === \"located\" && p.coords ? p.coords.latitude : text.length;";
    with_source(dir.path(), &source(call), |req| {
        let bundle = build_with_hoisted_packages(&req).unwrap();
        assert!(bundle
            .bundle_mjs
            .contains("@exact/location#getCurrentPosition"));
        assert!(!bundle.bundle_mjs.contains("geolocationPermission"));
        exact_js_ts_build::compile_to_ibc(&bundle).unwrap();
    });
    let types = "const p: GeolocationResult | null = null; return p ? 1 : text.length;";
    with_source(dir.path(), &source(types), |req| {
        let bundle = build_with_hoisted_packages(&req).unwrap();
        assert_eq!(bundle.manifest.exports, ["countLetters"]);
    });
    let wrong = "return (await getCurrentPosition()).status === \"nearby\" ? 1 : text.length;";
    with_source(dir.path(), &source(wrong), |req| {
        let error = build_with_hoisted_packages(&req).unwrap_err().to_string();
        assert!(error.contains("TS2367"), "{error}");
    });
    // Only a Linux reminder reads this option, and only Contract can send one.
    let tap = r#"import { scheduleLocal } from "@exact/notifications";
export async function countLetters(text: string): Promise<number> {
  await scheduleLocal({ id: text, title: text, tapUrl: "/" });
  return text.length;
}
"#;
    with_source(dir.path(), tap, |req| {
        let error = build_with_hoisted_packages(&req).unwrap_err().to_string();
        assert!(error.contains("TS2353"), "{error}");
    });
    with_source(dir.path(), &tap.replace(", tapUrl: \"/\"", ""), |req| {
        let bundle = build_with_hoisted_packages(&req).unwrap();
        assert!(bundle.bundle_mjs.contains("tapUrl"));
    });
}
