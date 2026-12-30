//! An app whose page follows the dial of its design, and the page at one value of it.
use exact_plan::Plan;

/// What takes the accent of the design, in an `accent-color` of its own and in none.
const ACCENTS: &str = r##"      input type="checkbox" checked=true aria-label="Box" testId="box" width=20 height=20
      input type="checkbox" switch checked=true aria-label="Switch" testId="switch"
      button "Go" buttonStyle="bordered-prominent" press=pick(100) testId="go"
      text "Words" color="AccentColor" testId="words"
      text "Linked" color="LinkText" testId="linked"
      column background-color="AccentColor" testId="fill" width=100 height=20:
        text "On" color="AccentColorText"
      column accent-color="#cc4411":
        input type="checkbox" checked=true aria-label="Own" testId="own" width=20 height=20
        column accent-color="auto":
          input type="checkbox" checked=true aria-label="Auto" testId="auto" width=20 height=20
"##;

fn accent(hue: &str) -> String {
    format!("light-dark(oklch(0.565 0.15 {hue}), oklch(0.8 0.15 {hue}))")
}

fn compile(design: &str, colour: &str, places: &str) -> Plan {
    let source = source(design, colour, places);
    build(&source.0, &source.1, None)
}

fn build(design: &str, source: &str, target: Option<&str>) -> Plan {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("app.forma"), design).unwrap();
    let app = dir.path().join("app.contract");
    std::fs::write(&app, source).unwrap();
    let built = contract::compile_path_for_build(&app, Default::default(), target);
    built.unwrap().compiled.0.unwrap().0
}

/// The design and the app.
fn source(design: &str, colour: &str, places: &str) -> (String, String) {
    let accent = accent(colour);
    let design = format!("forma dial\n{design}\ntheme\n  bg.page = oklch(0.6 0.12 {colour})\n");
    // An app without a dial names the colours that the other one computes.
    let (design, root, places) = match design.contains("runtime") {
        true => (
            format!("{design}  AccentColor = {accent}\n"),
            String::new(),
            places.to_owned(),
        ),
        false => (
            design,
            format!(" accent-color=\"{accent}\""),
            places.replace(
                "accent-color=\"auto\"",
                &format!("accent-color=\"{accent}\""),
            ),
        ),
    };
    let slider = match design.contains("runtime") {
        true => r#"value=dial("hue") input=pick"#,
        false => "value=wanted input=pick",
    };
    let set = match design.contains("runtime") {
        true => r#"setDial("hue", value)"#,
        false => "wanted = value",
    };
    let source = format!(
        r#"component App:
  state wanted = 295
  action pick(value: number):
    {set}
  view:
    column width="100%" height="100%" background-color="bg.page"{root}:
      input type="range" min=0 max=360 step=1 {slider} aria-label="Hue" testId="hue" width=200 height=20
{places}"#
    );
    (design, source)
}

const DIAL: &str = "\ndials\n  hue: number = 295  in 0..360  step=1  runtime persist\n";

pub fn app() -> Plan {
    compile(DIAL, "hue", "")
}

pub fn fixed(hue: u32) -> Plan {
    compile("", &hue.to_string(), "")
}

/// Controls and paint in the accent, which follows the dial or has the colours of one `hue`.
#[allow(dead_code)]
pub fn accents(hue: Option<u32>) -> Plan {
    match hue {
        None => compile(DIAL, "hue", ACCENTS),
        Some(hue) => compile("", &hue.to_string(), ACCENTS),
    }
}

/// As [`accents`] at one `hue`, with the colours in the design and none on the root.
#[allow(dead_code)]
pub fn designed(hue: u32) -> Plan {
    let hue = hue.to_string();
    let (design, app) = source("", &hue, ACCENTS);
    let accent = accent(&hue);
    let app = app.replacen(&format!(" accent-color=\"{accent}\":"), ":", 1);
    build(
        &format!("{design}  AccentColor = {accent}\n"),
        &app,
        Some("linux"),
    )
}
