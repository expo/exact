use super::{root, FIELD_CASES, FIELD_HARNESS};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn sim_sdk() -> String {
    let out = Command::new("xcrun")
        .args(["--sdk", "iphonesimulator", "--show-sdk-path"])
        .output()
        .expect("xcrun --sdk iphonesimulator --show-sdk-path");
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn sim_target() -> String {
    let arch = std::env::consts::ARCH;
    let swift_arch = if arch == "aarch64" { "arm64" } else { "x86_64" };
    format!("{swift_arch}-apple-ios16.0-simulator")
}

fn compile_swift(header: &Path, files: &[&Path], defines: &[&str], out_bin: &Path) {
    let sdk = sim_sdk();
    let triple = sim_target();
    let mut args = vec![
        "swiftc".to_owned(),
        "-parse-as-library".to_owned(),
        "-sdk".to_owned(),
        sdk,
        "-target".to_owned(),
        triple,
        "-swift-version".to_owned(),
        "5".to_owned(),
        "-import-objc-header".to_owned(),
        header.to_str().unwrap().to_owned(),
    ];
    for def in defines {
        args.push("-D".to_owned());
        args.push((*def).to_owned());
    }
    for file in files {
        args.push(file.to_str().unwrap().to_owned());
    }
    args.push("-o".to_owned());
    args.push(out_bin.to_str().unwrap().to_owned());
    let out = Command::new("xcrun")
        .args(&args)
        .output()
        .expect("run swiftc");
    assert!(
        out.status.success(),
        "swiftc failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

pub(super) fn compiler(
    tmp: &tempfile::TempDir,
    list: bool,
) -> impl Fn(&str, bool, Option<(&str, &str)>) -> PathBuf + '_ {
    let swift = root().join("apple/swift");

    let header = tmp.path().join("Scene.h");
    let scene = tmp.path().join("Scene.swift");
    let hooks = tmp.path().join("SearchHooks.swift");
    let harness = tmp.path().join("Harness.swift");
    fs::write(&header, exact_scene::NATIVE_C_HEADER).unwrap();
    fs::write(&scene, exact_scene::NATIVE_SWIFT).unwrap();
    let cases = if list {
        include_str!("ListSearchProbe.swift")
    } else {
        FIELD_CASES
    };
    fs::write(&harness, [FIELD_HARNESS, cases].concat()).unwrap();
    move |label: &str, padded: bool, mutation: Option<(&str, &str)>| {
        let mut defines = vec![
            "FIELD",
            "NATIVE_HINTS",
            "FIELD_POLICY",
            "FIELD_INPUT",
            "FIELD_CHANGE",
            "CAPTURED_SHOWN",
        ];
        let mut source = exact_apple_tool::build::standalone_search_hooks(padded);
        source.push_str(include_str!("../../../controls/FieldLength.swift"));
        source.push_str(include_str!("../../../controls/FieldLimit.swift"));
        source.push_str(include_str!("../../../controls/FieldPaste.swift"));
        if !list {
            source.push_str(include_str!(
                "../../../controls/FieldCompletionReturn.swift"
            ));
        }
        source.push_str(include_str!("../../../scene/ComposedDraft.swift"));
        source.push_str(include_str!("../../../swift/CompositionStart.swift"));
        source.push_str(include_str!("../../../swift/CompositionEnd.swift"));
        source.push_str(include_str!("../../../search/SearchField.swift"));
        source.push_str(include_str!("../../../controls/HintSize.swift"));
        source.push_str(&include_str!("../../../search/InlineSearch.swift").replace(
            "UIAccessibility.post(notification: .layoutChanged, argument: nil)",
            "textInputHost?.layouts.append(cancelBar != nil)",
        ));
        let (offsets, _) = include_str!("../../../search/SearchTokens.swift")
            .split_once("@MainActor func searchQueryRange")
            .unwrap();
        source.push_str(offsets);
        source.push_str(include_str!("../../../keyboard/FieldKeys.swift"));
        source.push_str("\nextension KeyWindow { func routeSearchKey(_ field: UITextField) { route(SearchKey(), from: field, on: ScreenController()) } }\n");
        source.push_str(include_str!("../../../swift/FieldFocus.swift"));
        source.push_str(include_str!("../../../swift/TakeFocus.swift"));
        source.push_str(include_str!("../../../swift/FieldAutofocus.swift"));
        source.push_str(include_str!("../../../swift/TextAreaSelection.swift"));
        source.push_str(include_str!("../../../selection/TextReplacement.swift"));
        source.push_str(include_str!("../../../swift/ReplaceText.swift"));
        source.push_str(include_str!("../../../search/FieldSuggestions.swift"));
        source.push_str(include_str!("../../../keyboard/KeyboardActions.swift"));
        source.push_str(include_str!("../../../swift/SelectEditorText.swift"));
        source.push_str(include_str!("../../../swift/FieldRangeUIKit.swift"));
        source.push_str(include_str!("../../../swift/RangeFrames.swift"));
        let field = tmp.path().join("Field.swift");
        let mut editor = include_str!("../../../swift/Field.swift").to_owned();
        let font = root().join("apple/search/SearchFont.swift");
        let insets = swift.join("InsetTextField.swift");
        let mut files: Vec<&Path> = vec![&scene, &field, &font, &hooks, &harness];
        let bar = root().join("apple/search/ListSearch.swift");
        let marked = swift.join("MarkedInput.swift");
        let appearance = swift.join("NativeAppearance.swift");
        if list {
            files.extend([bar.as_path(), marked.as_path(), appearance.as_path()]);
        }
        if padded {
            files.push(&insets);
            source.push_str(include_str!("../../../search/InsetSearchTextField.swift"));
        } else {
            defines.push("UNPADDED");
        }
        if let Some((from, to)) = mutation {
            let file = if source.contains(from) {
                &mut source
            } else {
                &mut editor
            };
            assert_eq!(file.matches(from).count(), 1, "{label}");
            *file = file.replacen(from, to, 1);
        }
        fs::write(&field, editor).unwrap();
        fs::write(&hooks, source).unwrap();
        let bin = tmp.path().join(label);
        compile_swift(&header, &files, &defines, &bin);
        bin
    }
}
