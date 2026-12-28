//! Consume the Apple projection at build time. The standalone plan keeps the action and derive.
use super::*;
use contract::agent_manifest::{agent_manifest, project_apple_intents};

use exact_plan::Plan;

fn literal(text: &str) -> String {
    declared::literal(text)
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

#[derive(Debug)]
pub struct Tools {
    pub(super) swift: String,
    pub(super) names: Vec<String>,
}

/// Leave unfaced tools for the ordinary table diagnostic, including its source ranges.
pub fn lower(
    manifest: &contract::Manifest,
    plan: &mut Plan,
    standalone: bool,
    app_dir: &Path,
) -> std::result::Result<Option<Tools>, String> {
    if plan.tools.is_empty() || !standalone || manifest.json.pointer("/intents/tools").is_none() {
        return Ok(None);
    }
    if app_dir.join("delivery.json").is_file() {
        return Err("App Intents bind the action and result in the bundled plan. Remove delivery.json or the tool declarations.".into());
    }
    let descriptors = project_apple_intents(&agent_manifest(plan)?);
    let mut swift = include_str!("../../../../intents/Tool.swift").to_owned();
    let mut shortcuts = String::new();
    let mut names = Vec::new();
    for row in &plan.tools {
        let name = plan.str(row.name);
        let face = &manifest.json["intents"]["tools"][name];
        let apple = &face["apple"];
        let need = |what: &str| {
            format!("iOS tool `{name}` needs {what}. Remove its tool declaration and intents.tools.{name} to build without it.")
        };
        let d = descriptors
            .iter()
            .find(|d| d["name"] == name)
            .filter(|_| apple.is_object())
            .ok_or_else(|| need("the apple door and an apple object"))?;
        if publication::supports_multiple_scenes(plan)
            || own::folder(manifest).is_some()
            || manifest.json.get("controls").is_some()
        {
            return Err(need(
                "one window without recording controls or a custom widget bundle",
            ));
        }
        exact_apple_stamp::plist::minimum_os(manifest, Some("17.0")).map_err(|e| e.to_string())?;
        let params = &d["parameters"];
        let key = params["required"][0].as_str().unwrap_or_default();
        let parameter = &params["properties"][key];
        if plan.action(row.action).params.len != 1
            || parameter["type"] != "string"
            || !d["parameterEntities"][key].is_null()
            || d["outputSchema"]["properties"]["value"]["anyOf"][0]["type"] != "number"
            || row.fails.is_some()
            || row.available.is_some()
            || !plan.sources.is_empty()
            || !plan.modules.is_empty()
            || plan.router.is_some()
            || d["consequence"] == "destroys"
        {
            return Err(need("a local action with one string parameter and numeric returns, without entities, routing, sources, modules, destroys, fails or available"));
        }
        let auth = match apple["authentication"].as_str() {
            None | Some("required") => "requiresAuthentication",
            Some("local") => "requiresLocalDeviceAuthentication",
            Some("always") => "alwaysAllowed",
            _ => return Err(need("a supported authentication policy")),
        };
        let title = d["title"].as_str().unwrap();
        let dialog = face["confirm"]["message"].as_str();
        let confirm = if dialog.is_some() || d["requiresConfirmation"] == true {
            format!("if #available(iOS 18.0, *) {{\n      try await requestConfirmation(dialog: {0})\n    }} else {{\n      try await requestConfirmation(result: .result(dialog: {0}))\n    }}", literal(dialog.unwrap_or(title)))
        } else {
            String::new()
        };
        let intent = format!("ExactTool_{name}");
        names.push(intent.clone());
        swift += &format!(
            r#"
struct {intent}: ForegroundContinuableIntent {{
  static let title: LocalizedStringResource = {title}
  static let description = IntentDescription({description})
  static let authenticationPolicy: IntentAuthenticationPolicy = .{auth}
  @available(iOS 26.0, *)
  static let supportedModes: IntentModes = [.background, .foreground(.dynamic)]
  @Parameter(title: {label}) var input: String

  func perform() async throws -> some IntentResult & ReturnsValue<Double> {{
    {confirm}
    let value = try await callTool({action}, {result}, input)
    return .result(value: value)
  }}
}}
"#,
            title = literal(title),
            description = literal(plan.str(row.description)),
            label = literal(parameter["title"].as_str().unwrap_or(key)),
            action = row.action.0,
            result = row.returns.unwrap().0
        );
        if let Some(phrases) = apple["phrases"].as_array().filter(|p| !p.is_empty()) {
            let phrases = phrases
                .iter()
                .map(|p| {
                    literal(p.as_str().unwrap())
                        .replace("${applicationName}", r#"\(.applicationName)"#)
                })
                .collect::<Vec<_>>()
                .join(", ");
            shortcuts += &format!("    AppShortcut(intent: {intent}(), phrases: [{phrases}], shortTitle: {}, systemImageName: \"app\"),\n", literal(title));
        }
    }
    if !shortcuts.is_empty() {
        swift += &format!("struct ToolShortcuts: AppShortcutsProvider {{\n  static let appShortcuts: [AppShortcut] = [\n{shortcuts}  ]\n}}\n");
    }
    plan.tools.clear();
    Ok(Some(Tools { swift, names }))
}

#[test]
fn only_the_standalone_build_consumes_the_apple_door() {
    let app = tempfile::tempdir().unwrap();
    let source = app.path().join("app.contract");
    fs::write(
        &source,
        r#"component App:
  state count = 0
  tool addNote writes additive "Add a note." = add
    returns count
  action add(title: string):
    count = count + 1
  view:
    text `${count}`
"#,
    )
    .unwrap();
    for door in ["apple", "web"] {
        fs::write(app.path().join("app.json"), json!({
            "id":"org.example.notes", "app":{"id":"org.example.notes","name":"Notes"},
            "intents":{"tools":{"addNote":{"title":"Add Note","apple":{"authentication":"local"},"doors":[door]}}}
        }).to_string()).unwrap();
        let manifest = contract::Manifest::read(app.path()).unwrap();
        let mut plan = contract::compile_path(&source).unwrap();
        assert!(lower(&manifest, &mut plan, false, app.path())
            .unwrap()
            .is_none());
        assert_eq!(plan.tools.len(), 1);
        let result = lower(&manifest, &mut plan, true, app.path());
        if door == "web" {
            assert!(result.is_err());
            assert_eq!(plan.tools.len(), 1);
        } else {
            let output = result.unwrap().unwrap();
            assert!(plan.tools.is_empty());
            assert!(output.swift.contains(".requiresLocalDeviceAuthentication"));
            assert!(output
                .swift
                .contains("requestConfirmation(dialog: \"Add Note\")"));
            assert!(!output.swift.contains("AppShortcutsProvider"));
        }
    }
}
