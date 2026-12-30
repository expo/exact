//! `contract forma check | eval | ir` (LLP 1121 D2): an app's design on its
//! own, found where the compiler finds it.

use crate::folder::Folder;
use std::path::Path;
use std::process::{Command, Output};

const DESIGN: &str = "forma t\n\naxes\n  dark-style = black | dim  under scheme=dark\n\ntheme\n  surface.card = light-dark(#ffffff, #000000)\n    when dark-style=dim: light-dark(#ffffff, #15202b)\n  brand = #c8102e\n";

fn app(design: &str) -> Folder {
    let dir = Folder::new();
    std::fs::write(
        dir.join("app.contract"),
        "component App\n  view\n    text \"a\" background-color=\"surface.card\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("app.forma"), design).unwrap();
    dir
}

pub(crate) fn contract(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_contract"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn import_css(dir: &Path, stylesheet: &str) -> Output {
    let css = dir.join("tokens.css");
    std::fs::write(&css, stylesheet).unwrap();
    Command::new(env!("CARGO_BIN_EXE_contract"))
        .args(["forma", "import", "css"])
        .arg(css)
        .arg("--app")
        .arg(dir)
        .output()
        .unwrap()
}

#[test]
fn a_manifest_names_its_design_file() {
    let dir = app(DESIGN);
    std::fs::rename(dir.join("app.forma"), dir.join("look.design")).unwrap();
    std::fs::write(
        dir.join("app.json"),
        r#"{"app":{"id":"test.design","name":"Design"},"forma":"look.design"}"#,
    )
    .unwrap();
    contract::compile_path(&dir.join("app.contract")).unwrap();
    let (ok, _, error) = contract(&["forma", "check", dir.to_str().unwrap()]);
    assert!(ok, "{error}");
}

#[test]
fn usage_lists_every_binding_language() {
    for (args, success) in [
        (vec!["forma"], false),
        (vec!["forma", "--help"], true),
        (vec!["forma", "gen"], false),
    ] {
        let (ok, out, error) = contract(&args);
        let said = out + &error;
        assert_eq!(ok, success, "{args:?}: {said}");
        assert!(
            said.contains("gen ts|rust|swift|kotlin <app dir | app.contract | file.forma>"),
            "{args:?}: {said}"
        );
    }
}

#[test]
fn family_stack_check_and_css_import_report_the_refused_value() {
    let dir = app("forma t\n\ntheme\n  family.text = \"Comic Sans MS\", cursive\n");
    let at = dir.to_str().unwrap();
    let (ok, _, error) = contract(&["forma", "check", at]);
    assert!(!ok && error.contains("app.forma:4:17:"), "{error}");
    assert!(error.contains("cursive"), "{error}");

    let file = dir.join("app.forma");
    std::fs::write(&file, "forma t\n").unwrap();
    let accepted = import_css(&dir, ":root { --ink: #222222; }");
    assert!(accepted.status.success(), "{accepted:?}");
    let before = std::fs::read_to_string(&file).unwrap();
    assert!(before.contains("ink = #222222  scheme=fixed"), "{before}");
    exact_forma::check(&before, &contract_lower::forma_vocab()).unwrap();

    let output = import_css(
        &dir,
        ":root { --hand: \"Comic Sans MS\", cursive; --empty: ''; --ink: #111111; }",
    );
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    let report = String::from_utf8_lossy(&output.stderr);
    assert!(
        report.contains("--hand") && report.contains("cursive") && report.contains("--empty"),
        "{report}"
    );
}

#[test]
fn a_refused_dark_scope_does_not_create_a_design() {
    let dir = app(DESIGN);
    let file = dir.join("app.forma");
    std::fs::remove_file(&file).unwrap();
    let output = import_css(&dir, ":root { --ink: #111111; } .dark { --ink: #eeeeee; }");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(!file.try_exists().unwrap());
    assert!(output.stdout.is_empty(), "{output:?}");
    let report = String::from_utf8_lossy(&output.stderr);
    assert!(
        report.contains("--ink")
            && report.contains(".dark")
            && report.contains("nothing written")
            && report.contains("@media (prefers-color-scheme: dark)"),
        "{report}"
    );

    let corrected = import_css(
        &dir,
        ":root { --ink: #111111; } @media (prefers-color-scheme: dark) { :root { --ink: #eeeeee; } }",
    );
    assert!(corrected.status.success(), "{corrected:?}");
    let written = std::fs::read_to_string(file).unwrap();
    assert!(
        written.contains("ink = light-dark(#111111, #eeeeee)"),
        "{written}"
    );
}

#[test]
fn check_eval_and_ir_read_the_apps_design() {
    let dir = app(DESIGN);
    let at = dir.to_str().unwrap();
    let (ok, out, _) = contract(&["forma", "check", at]);
    assert!(
        ok && out.contains("2 tokens, 1 axis (2 tuples): checked"),
        "{out}"
    );
    let (ok, out, _) = contract(&["forma", "eval", &format!("{at}/app.contract")]);
    assert!(ok, "{out}");
    assert_eq!(
        out,
        "surface.card = light-dark(#ffffffff, #000000ff)\nbrand = #c8102eff\n"
    );
    // The flag after the path or before it.
    for args in [
        ["forma", "eval", at, "--mode", "dark-style=dim"],
        ["forma", "eval", "--mode", "dark-style=dim", at],
    ] {
        let (ok, out, _) = contract(&args);
        assert!(
            ok && out.starts_with("surface.card = light-dark(#ffffffff, #15202bff)\n"),
            "{out}"
        );
    }
    let (ok, out, _) = contract(&["forma", "ir", &format!("{at}/app.forma")]);
    assert!(
        ok && out.contains("\"format\": 1") && out.contains("\"tuples\": 2"),
        "{out}"
    );
}

#[test]
fn eval_json_resolves_the_selected_mode_without_rounding_colors() {
    let dir = app("json", &format!(
        "{DESIGN}  ink = color(srgb 0.123456 0 0 / 0.25)\n  neutral = oklch(from #808080 l calc(c - 0.2) 40)\n  leaf = hsl(120 50% 50% / 0.5)\n  vast = lab(100 1e300 -1e300)\n  text.primary = CanvasText\n  space: length = 2.5px\n  caption: type = 400 14px/1.2\n  shade: box-shadow = 0 1px 2px surface.card\nicons\n  icon.home = icon(sf \"house\")\n"
    ));
    let at = dir.to_str().unwrap();
    let (ok, out, err) = contract(&["forma", "eval", "--json", at, "--mode", "dark-style=dim"]);
    assert!(ok, "{err}");
    let tokens: serde_json::Value = serde_json::from_str(&out).unwrap();
    let pair = &tokens["ink"]["rgba"];
    assert_eq!(pair[0], pair[1]);
    assert!((pair[0][0].as_f64().unwrap() - 0.123456).abs() < 1e-10);
    assert_eq!(pair[0][3], 0.25);
    // A negative chroma is gray, as its fallback and every host have it.
    let gray = &tokens["neutral"];
    for channel in 0..3 {
        let rgba = gray["rgba"][0][channel].as_f64().unwrap();
        assert!((rgba - 128.0 / 255.0).abs() < 1e-3, "{gray}");
    }
    assert_eq!(gray["fallback"][0], "#808080ff");
    // The channels Forma mixes, not the bytes of `css`.
    let leaf = &tokens["leaf"];
    assert_eq!(leaf["css"], "#40bf4080");
    for (channel, want) in [0.25, 0.75, 0.25, 0.5].into_iter().enumerate() {
        let rgba = leaf["rgba"][0][channel].as_f64().unwrap();
        assert!((rgba - want).abs() < 1e-10, "{leaf}");
    }
    // Channels that overflow are still numbers, and agree with the fallback.
    let vast = &tokens["vast"];
    assert_eq!(vast["fallback"][0], "#0000ffff");
    for (channel, want) in [0.0, 0.0, 1.0, 1.0].into_iter().enumerate() {
        let rgba = vast["rgba"][0][channel].as_f64();
        assert!(rgba.is_some_and(|v| (v - want).abs() < 1e-10), "{vast}");
    }
    // The host picks a role's color, so it has only a fallback.
    let label = &tokens["text.primary"];
    assert!(
        label["fallback"][0].is_string() && label.get("rgba").is_none(),
        "{label}"
    );
    assert_eq!(tokens["surface.card"]["fallback"][1], "#15202bff");
    assert_eq!(tokens["space"]["px"], 2.5);
    assert_eq!(tokens["caption"]["font-size"], "14px");
    assert_eq!(
        tokens["shade"]["fallback"],
        "0px 1px 2px light-dark(#ffffffff, #15202bff)"
    );
    assert_eq!(tokens["icon.home"]["sf"], "house");
    assert!(!contract(&["forma", "eval", at, "--json", "--json"]).0);
    assert!(contract(&["--help"])
        .1
        .contains("[--mode <axis>=<value>] [--json]"));
    let _ = std::fs::remove_dir_all(dir);
}

/// A warning about a component's parameter names the file that declares it.
#[test]
fn check_and_json_warnings_name_the_declaring_file() {
    let dir = app("warned", "forma t\n");
    std::fs::write(
        dir.join("app.contract"),
        "component Card\n  params\n    title: type = \"700 17px\"\n  view\n    text \"a\" font=\"param.title\"\n\ncomponent App\n  view\n    Card()\n",
    )
    .unwrap();
    let at = dir.to_str().unwrap();
    for args in [
        &["forma", "check", at][..],
        &["forma", "eval", at, "--json"],
    ] {
        let (ok, out, err) = contract(args);
        assert!(ok, "{err}");
        assert!(
            err.starts_with("app.contract:3:")
                && err.contains("forma-type-fixed: `app.contract#Card.title`"),
            "{err}"
        );
        assert!(!out.contains("forma-type-fixed"), "{out}");
    }
    // A refused mode prints its refusal alone.
    let (ok, _, err) = contract(&["forma", "eval", at, "--json", "--mode", "size=big"]);
    assert!(!ok && err.starts_with("contract forma eval:"), "{err}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn fmt_writes_the_layout_and_check_writes_nothing() {
    let dir = app("forma t\ntheme\n    ink=#000000\n");
    let at = dir.to_str().unwrap();
    let file = dir.join("app.forma");
    let (ok, _, err) = contract(&["forma", "fmt", "--check", at]);
    assert!(!ok && err.contains("not in forma fmt's layout"), "{err}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "forma t\ntheme\n    ink=#000000\n"
    );
    let (ok, out, _) = contract(&["forma", "fmt", at]);
    assert!(ok && out.contains("formatted"), "{out}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "forma t\n\ntheme\n  ink = #000000\n"
    );
    let (ok, _, _) = contract(&["forma", "fmt", at, "--check"]);
    assert!(ok);
}

#[test]
fn a_refusal_names_its_line_and_a_mode_is_axis_equals_value() {
    let dir = app("forma t\n\ntheme\n  a = #zzz\n");
    let (ok, _, err) = contract(&["forma", "check", dir.to_str().unwrap()]);
    assert!(!ok && err.contains("app.forma:4:7: forma-kind:"), "{err}");
    // What the compiler refuses of a design beyond the crate's check.
    let words = app("forma t\n\ntheme\n  top = #000000\n");
    let (ok, _, err) = contract(&["forma", "check", words.to_str().unwrap()]);
    assert!(
        !ok && err.contains("app.forma:4:3: lower-theme-name:"),
        "{err}"
    );
    let good = app(DESIGN);
    let at = good.to_str().unwrap();
    for modes in [
        "dark-style:dim",
        "dark-style=grey",
        "dark-style=dim,dark-style=black",
    ] {
        let (ok, _, err) = contract(&["forma", "eval", at, "--mode", modes]);
        assert!(!ok && err.contains("contract forma eval"), "{modes}: {err}");
    }
    let (ok, _, err) = contract(&["forma", "check", Folder::new().to_str().unwrap()]);
    assert!(!ok && err.contains("has no design"), "{err}");
}

/// An importer's whole transaction, every offer accepted, compiles: the
/// Forma checker does not see what lowering refuses, such as a role
/// override that varies by an app axis (`forma-role-axis`).
#[test]
fn a_shadcn_import_with_every_offer_accepted_compiles() {
    use exact_forma::import::shadcn;
    let vocab = contract_lower::forma_vocab();
    let read = |file: &str| {
        std::fs::read_to_string(format!(
            "{}/../../forma/tests/import/{file}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    };
    let empty = "forma app\n";
    // Each fixture over an empty design, then a design whose own axis keeps
    // a `when` on the token.
    for (file, before, css) in [
        ("shadcn-neutral.css", empty, read("shadcn-neutral.css")),
        ("shadcn-blue.css", empty, read("shadcn-blue.css")),
        ("shadcn-neutral-themes.css", empty, read("shadcn-neutral-themes.css")),
        (
            "kept-when",
            "forma app\n\naxes\n  density = default | compact\n\ntheme\n  shadcn.primary = #111111\n    when density=compact: #222222\n",
            ":root { --primary: #333333; --background: #ffffff; }".to_string(),
        ),
    ] {
        let import = shadcn::import(&css, "shadcn", &exact_forma::parse(before).unwrap(), &vocab).unwrap();
        let mut ops = import.ops.clone();
        ops.extend(import.offers.iter().flat_map(|o| o.ops.clone()));
        let design = exact_forma::apply_all(before, &ops, &vocab).unwrap().text;
        let dir = app(&design);
        std::fs::write(
            dir.join("app.contract"),
            "component App\n  view\n    text \"a\" color=\"shadcn.primary\" background-color=\"shadcn.background\"\n",
        )
        .unwrap();
        if let Err(e) = contract::compile_path(&dir.join("app.contract")) {
            panic!("{file}: {e:?}\n{design}");
        }
    }
}

/// A role the design already binds to a token the import makes vary is
/// named in an offer, with no operations; accepted as it is, the build
/// refuses it with the rule the note quotes.
#[test]
fn a_design_role_a_shadcn_import_makes_vary_is_named_and_refused() {
    use exact_forma::import::shadcn;
    let vocab = contract_lower::forma_vocab();
    let before = "forma app\n\ntheme\n  shadcn.primary = #ff0000\n  AccentColor = shadcn.primary\n";
    let css = ":root { --primary: #ff0000; } .theme-blue { --primary: #0000ff; }";
    let import =
        shadcn::import(css, "shadcn", &exact_forma::parse(before).unwrap(), &vocab).unwrap();
    let named = import.offers.iter().find(|o| {
        o.note
            .as_deref()
            .is_some_and(|n| n.starts_with("the design's `AccentColor`"))
    });
    assert!(
        named.is_some_and(|o| o.ops.is_empty()),
        "{:?}",
        import.offers
    );
    let design = exact_forma::apply_all(before, &import.ops, &vocab)
        .unwrap()
        .text;
    let dir = app(&design);
    std::fs::write(
        dir.join("app.contract"),
        "component App\n  view\n    text \"a\" color=\"shadcn.primary\"\n",
    )
    .unwrap();
    let e = contract::compile_path(&dir.join("app.contract")).unwrap_err();
    assert_eq!(e.id, "forma-role-axis", "{e:?}");
}

/// Astryx's whole transaction, both offers accepted, compiles.
#[test]
fn an_astryx_import_with_every_offer_accepted_compiles() {
    use exact_forma::import::astryx;
    let vocab = contract_lower::forma_vocab();
    let json = std::fs::read_to_string(format!(
        "{}/../../forma/tests/import/astryx-neutral.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let empty = "forma app\n";
    let import =
        astryx::import(&json, "astryx", &exact_forma::parse(empty).unwrap(), &vocab).unwrap();
    let mut ops = import.ops.clone();
    ops.extend(import.offers.iter().flat_map(|o| o.ops.clone()));
    let design = exact_forma::apply_all(empty, &ops, &vocab).unwrap().text;
    assert!(design.contains("AccentColor = astryx.accent"), "{design}");
    let dir = app(&design);
    std::fs::write(
        dir.join("app.contract"),
        "component App\n  view\n    text \"a\" color=\"astryx.accent\"\n",
    )
    .unwrap();
    if let Err(e) = contract::compile_path(&dir.join("app.contract")) {
        panic!("{e:?}\n{design}");
    }
}

/// An icon naming another reads in an app with no params, as the build
/// reads it: `check`, `eval` and `export` refused it (`forma-kind`) where
/// only the params fold resolved it (an export leaves icons out).
#[test]
fn an_icon_alias_reads_without_params() {
    let design =
        format!("{DESIGN}\nicons\n  icon.house = icon(sf \"house\")\n  icon.home = icon.house\n");
    let dir = app(&design);
    let at = dir.to_str().unwrap();
    for verb in [
        &["forma", "check", at][..],
        &["forma", "eval", at],
        &["forma", "export", "dtcg", at],
    ] {
        let (ok, _, err) = contract(verb);
        assert!(ok, "{verb:?}: {err}");
    }
}
