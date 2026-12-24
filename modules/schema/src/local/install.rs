//! Sources copied into the app by the module installer.
pub fn files(name: &str) -> Result<Vec<(String, String)>, String> {
    // Embed the contract at the module root. Copy each other file beside it
    // or under the host that loads it.
    macro_rules! package {
        ($module:literal, $($file:literal $(=> $host:literal)?),+ $(,)?) => {
            ($module, &[
                ("module.contract", include_str!(concat!("install/", $module, "/module.contract"))),
                $((
                    concat!($($host, "/",)? $file),
                    include_str!(concat!("install/", $module, "/", $file)),
                )),+
            ] as &[(&str, &str)])
        };
    }
    let packages = [
        package!("audio", "Provider.swift" => "ios", "Audio.kt" => "android", "index.mjs" => "web"),
        package!("camera", "Provider.swift" => "apple", "index.mjs" => "web"),
        package!("contacts", "Provider.swift" => "apple"),
        package!("maps", "package.json", "index.mjs" => "web"),
        package!("reminders", "Provider.swift" => "apple"),
        package!("scanner", "Provider.swift" => "apple"),
        package!("speech", "Provider.swift" => "apple"),
        package!("speech-synthesis", "Provider.swift" => "apple",
            "Speech.kt" => "android",
            "AndroidManifest.xml" => "android",
            "index.mjs" => "web",),
        package!("storage", "Provider.swift" => "apple", "Files.swift" => "apple", "Storage.kt" => "android"),
    ];
    let Some((_, entries)) = packages.into_iter().find(|(module, _)| *module == name) else {
        let [others @ .., last] = packages.map(|(module, _)| module);
        return Err(format!("Choose {} or {last}.", others.join(", ")));
    };
    Ok(entries
        .iter()
        .map(|&(path, text)| (path.into(), text.into()))
        .collect())
}

/// A new package has one working call on each target.
pub fn starter(name: &str) -> Vec<(String, String)> {
    let class = crate::codegen::pascal_slug(name);
    let swift = format!(
        r#"import ExactAppModules
import struct ExactModules.CallContext

final class {class}Module: ExactModule {{
    func read(context: CallContext, args: Local{class}_ReadArgs) async throws -> String {{
        "ready"
    }}
}}
"#
    );
    let kotlin = format!(
        r#"package {}

import exact.android.ExactModule
import exact.android.ExactModuleContext

fun exactModule(context: ExactModuleContext): ExactModule = object : ExactModule(context) {{}}

suspend fun read(context: ExactModuleContext): String = "ready"
"#,
        super::kotlin_package(name)
    );
    vec![
        (
            "module.contract".to_string(),
            "module:\n  async read() -> string\n".into(),
        ),
        (
            "web/index.mjs".to_string(),
            "export async function read() { return \"ready\" }\n".into(),
        ),
        (format!("ios/{class}.swift"), swift.clone()),
        (format!("macos/{class}.swift"), swift),
        (format!("android/{class}.kt"), kotlin),
    ]
}
