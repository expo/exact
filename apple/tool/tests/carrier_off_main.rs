#![cfg(target_os = "macos")]
//! A slow app.ts call runs on the app worker: the main run loop keeps turning while it
//! runs, and its reply still reaches the scene.
use exact_apple_tool::{build, simulator::Simulator};

const CONTRACT: &str = r#"component App:
  resource slow = slowAnswer() as shape string else empty()
  view:
    column:
      text slow
"#;

// About 1.5 s of work, under the 2 s runaway watchdog.
const APP: &str = "export function slowAnswer(): string {\n  const end = Date.now() + 1500;\n  while (Date.now() < end) {}\n  return \"done\";\n}\nexport const grants = \"clock\";\n";

#[test]
#[ignore = "builds an app.ts app and opens it on an owned iOS simulator"]
fn a_slow_app_call_leaves_the_main_run_loop_turning() -> exact_apple_tool::Result<()> {
    let app = tempfile::tempdir().unwrap();
    std::fs::write(app.path().join("app.contract"), CONTRACT).unwrap();
    std::fs::write(app.path().join("app.ts"), APP).unwrap();
    let name = format!("carrier-off-main-{}", std::process::id());
    let product = build::build_app_core_from(
        build::Options {
            simulator: true,
            development: false,
            reference: false,
        },
        &name,
        &app.path().join("app.contract"),
    )?;
    let mut device = Simulator::fresh_named(&name)?;
    let result = (|| -> exact_apple_tool::Result<_> {
        device.install(&product)?;
        let (tree, pid) = device.launch(&product, "slow.json", &["--main-stall-probe"])?;
        device.stop(pid)?;
        Ok(tree)
    })();
    device.delete()?;
    let tree = result?;
    assert_eq!(tree["sessions"][0]["refusal"], "");
    // On a blocking carrier the first frame waits for the whole call.
    let first = tree["launchProxyMs"]
        .as_f64()
        .expect("launch proxy reported");
    assert!(first < 1000., "first frame after {first} ms: {tree}");
    let longest = tree["mainStallMs"].as_f64().expect("stall probe reported");
    assert!(longest < 500., "main thread stalled {longest} ms: {tree}");
    let texts: Vec<_> = tree["sessions"][0]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["text"].as_str())
        .collect();
    assert!(texts.contains(&"done"), "{tree}");
    Ok(())
}
