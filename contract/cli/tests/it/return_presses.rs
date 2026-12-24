//! `-exact-return-presses` (LLP 1115.000 D7.3): a container's opt-in to
//! Chromium's Return on a focused button, which the Mac host reads.

use crate::exact_runner::Kernel;
use crate::exact_runner::Runner;
use exact_kernel_style::PropId;

fn app(value: &str) -> String {
    format!(
        "component App\n  state on = \"descendants\"\n  view\n    column -exact-return-presses={value} testId=\"transcript\"\n      button \"Copy\"\n"
    )
}

#[test]
fn the_container_carries_the_word_to_the_host() {
    let plan = contract::compile(&app("\"descendants\"")).unwrap_or_else(|e| panic!("{e}"));
    let r = Runner::boot(plan, (), Kernel::with_monospace(), Default::default(), "/").unwrap();
    let key = r.kernel().find_by_test_id("transcript")[0];
    let id = r.kernel().node_by_key(key).unwrap().id;
    assert_eq!(
        r.kernel()
            .node(id)
            .unwrap()
            .props
            .str(PropId::ReturnPresses),
        Some("descendants")
    );
}

#[test]
fn it_takes_descendants_or_none() {
    for value in ["\"descendants\"", "\"none\"", "on"] {
        contract::compile(&app(value)).unwrap_or_else(|e| panic!("{value}: {e}"));
    }
    for value in ["\"\"", "\"all\"", "\"children\""] {
        let error = contract::compile(&app(value)).unwrap_err().to_string();
        assert!(
            error.contains("lower-attr-value") && error.contains("`-exact-return-presses` takes"),
            "{value}: {error}"
        );
    }
}

#[test]
fn one_header_press_can_be_the_apple_confirmation() {
    let path = std::path::Path::new("app.contract");
    let source = r#"routes nav:
  home "/":
    edit "/edit" modal
component App:
  state invalid = false
  action save:
    nav = back(nav)
  view:
    main navigationKey=`${top(nav).id}`:
      for e in stack(nav) key=e.id:
        column navigationKey=`${e.id}`:
          header:
            h1 "Editor"
            button "Save" press=save disabled=invalid -exact-return-presses="default"
"#;
    let (plan, map) = contract::compile_path_source_mapped(path, source).unwrap();
    let saved = exact_plan::Plan::decode(&plan.encode()).unwrap();
    for host in ["macos", "ios", "web", "android", "windows", "linux"] {
        for (candidate, source_map) in [(&plan, Some(&map)), (&saved, None)] {
            let checked = contract::check_plan_target(candidate, host, source_map, path);
            if matches!(host, "macos" | "ios") {
                checked.unwrap();
            } else {
                let error = &checked.unwrap_err()[0];
                if source_map.is_some() {
                    assert_eq!(error.span.line, 14);
                }
                let message = &error.message;
                assert!(
                    message.contains(host)
                        && message.contains("-exact-return-presses")
                        && message.contains("Remove"),
                    "{message}"
                );
            }
        }
    }
    for bad in [
        source.replace("header:", "column:"),
        source.replace(
            "column navigationKey",
            "column navigationBar=\"none\" navigationKey",
        ),
        source
            .replace(
                "          header:",
                "          column:\n            header:",
            )
            .replace("            h1", "              h1")
            .replace("            button", "              button"),
        source.replace("press=save ", ""),
        source.replace("header:", "header appearance=\"none\":"),
        source.replace(
            "h1",
            "button \"More\" press=save -exact-return-presses=\"default\"\n            h1",
        ),
        source.replace("\"default\"", "(invalid ? \"none\" : \"default\")"),
        app("\"default\""),
    ] {
        let error = contract::compile(&bad).unwrap_err();
        assert!(error.message.contains("-exact-return-presses"), "{error}");
    }
}
