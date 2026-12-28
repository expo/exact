use super::*;

#[test]
fn swift_conformance_selects_one_shortcut_provider() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let out = temp.path();
    let source = out.join("Editor.swift");
    let files = [source.clone()];
    let providers = [("Editor", files.as_slice()), ("Other", files.as_slice())];
    let select = || shortcut_provider(out, providers);
    let values = out.join("Editor.swiftconstvalues");
    fs::write(&values, r#"[{"conformances":["AppIntents.AppIntent"]}]"#)?;
    assert!(select()?.is_none());
    let provider = r#"[{"conformances":["AppIntents.AppShortcutsProvider"]}]"#;
    fs::write(&values, provider)?;
    assert_eq!(select()?, Some(providers[0]));
    fs::write(out.join("Other.swiftconstvalues"), provider)?;
    let error = select().unwrap_err().to_string();
    assert!(
        error.contains("Editor") && error.contains("Other"),
        "{error}"
    );

    // Removing the declaration must also retire the previous compiler output.
    fs::write(&source, "struct Editor {}")?;
    let mut flags = Vec::new();
    collect_shortcuts(out, "Editor", &files, &mut flags)?;
    assert!(flags.is_empty());
    assert_eq!(select()?, Some(providers[1]));
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "links a standalone iOS app twice with Xcode"]
fn linked_provider_refreshes_shortcut_phrases() -> Result<()> {
    let app = tempfile::tempdir()?;
    let source = app.path().join("app.contract");
    fs::write(
        &source,
        r#"use openEditor from "local/dictation"
component App:
  mutation answer as shape string
  action open:
    send answer = openEditor()
  view:
    button "Open" press=open
"#,
    )?;
    fs::write(
        app.path().join("app.json"),
        r#"{"app":{"id":"org.example.dictation","name":"Dictation"},"packages":["local/dictation"],"host":{"ios":{"minimumOS":"18.0"}}}"#,
    )?;
    let package = app.path().join("modules/dictation");
    let ios = package.join("ios");
    fs::create_dir_all(&ios)?;
    fs::write(
        package.join("module.contract"),
        "module:\n  async openEditor() -> string\n",
    )?;
    fs::write(
        ios.join("Dictation.swift"),
        r#"import ExactAppModules
import struct ExactModules.CallContext

final class DictationModule: ExactModule {
  func openEditor(context: CallContext, args: LocalDictation_OpenEditorArgs) async throws -> String {
    "Editor"
  }
}
"#,
    )?;
    fs::write(
        ios.join("Intent.swift"),
        r#"import AppIntents

struct OpenDictation: AppIntent {
  static let title: LocalizedStringResource = "Open Dictation"
  static let openAppWhenRun = true

  func perform() async throws -> some IntentResult { .result() }
}
"#,
    )?;
    for verb in ["Start", "Begin"] {
        fs::write(
            ios.join("Shortcuts.swift"),
            format!(
                r#"import AppIntents

struct DictationShortcuts: AppShortcutsProvider {{
  static nonisolated var appShortcuts: [AppShortcut] {{
    AppShortcut(
      intent: OpenDictation(),
      phrases: ["{verb} with \(.applicationName)", "Dictate in \(.applicationName)"],
      shortTitle: "Open Dictation", systemImageName: "mic")
  }}
}}
"#
            ),
        )?;
        let product = build_path(Options::release(true), "dictation", &source, true)?;
        let path = product
            .bundle
            .join("Metadata.appintents/extract.actionsdata");
        assert!(path.is_file(), "missing {}", path.display());
        let data: Value = serde_json::from_slice(&fs::read(path)?)?;
        let action = &data["actions"]["OpenDictation"];
        assert_eq!(
            action["fullyQualifiedTypeName"],
            "LocalDictation.OpenDictation"
        );
        assert_eq!(action["openAppWhenRun"], true);
        let shortcut = &data["autoShortcuts"][0];
        assert_eq!(shortcut["actionIdentifier"], "OpenDictation");
        let phrases = shortcut["phraseTemplates"].as_array().unwrap();
        assert_eq!(phrases.len(), 2);
        assert_eq!(
            phrases[0]["key"],
            format!("{verb} with ${{applicationName}}")
        );
        assert_eq!(phrases[1]["key"], "Dictate in ${applicationName}");
    }
    Ok(())
}
