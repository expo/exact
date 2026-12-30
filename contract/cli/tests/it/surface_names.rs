//! `lower-surface-unknown`: a resource reads a surface that no canvas of the app draws.

use super::warnings::warned;

const ID: &str = "lower-surface-unknown";
const GAME: &str = "      if big:\n        canvas surface=world() width=\"100%\" height=\"100%\"\n";

fn app(name: &str, canvas: &str) -> String {
    format!(
        "use shader from \"@exact/shader\"\ntype Hud = {{ score: number }}\ncomponent App:\n  resource hud = exactSurface(\"{name}\") as shape Hud\n  state big = false\n  view:\n    column:\n{canvas}      text `${{hud.score}}`\n"
    )
}

#[test]
fn a_surface_that_no_canvas_draws_is_named_at_its_reader() {
    let game = |name| app(name, GAME).replace("use shader from \"@exact/shader\"\n", "");
    assert_eq!(warned(&game("wrold")), [(ID.to_string(), 3)]);
    let (_, warnings) = contract::compile_warned(&game("wrold"));
    assert_eq!(
        warnings[0].message,
        "surface `wrold` is not used by a canvas, so this record keeps its default values. The app's canvases are `world`"
    );
    // A host publishes the last two itself.
    for name in ["world", "terminal", "exact.navigation"] {
        assert_eq!(warned(&game(name)), [], "{name}");
    }
    // The module of a page without a canvas publishes any record.
    assert_eq!(warned(&game("pick").replace(GAME, "")), []);
}

#[test]
fn a_shader_is_known_by_the_id_of_its_canvas() {
    let dir = std::env::temp_dir().join(format!("contract-surface-names-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("app.json"),
        r#"{"app":{"id":"example.fog","name":"Fog"},"packages":["@exact/shader"]}"#,
    )
    .unwrap();
    let path = dir.join("app.contract");
    let fog = "      canvas id=\"fog\" surface=shader(src=\"assets/fog.wgsl\") height=\"10rem\"\n";
    let found = ["fog", "fgo"].map(|name| {
        std::fs::write(&path, app(name, &format!("{GAME}{fog}"))).unwrap();
        let (result, warnings) = contract::compile_path_all_warned(&path, false);
        result.unwrap();
        let mine = warnings.into_iter().find(|w| w.id == ID);
        mine.map(|w| (w.span.line, w.message))
    });
    std::fs::remove_dir_all(&dir).unwrap();
    let [None, Some((4, message))] = found else {
        panic!("{found:?}");
    };
    assert!(
        message.ends_with("canvases are `fog`, `world`"),
        "{message}"
    );
}
