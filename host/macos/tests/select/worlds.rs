use super::*;

fn links(worlds: &str, canvases: &str) -> String {
    let source = format!("component App:\n  view:\n    column:\n{canvases}");
    let plan = contract::compile(&source).unwrap();
    let app = format!(r#"{{"app":{{"id":"dev.exact.game","name":"Game"}},"worlds":{worlds}}}"#);
    let config = MacosAppConfig::parse_json(&app, "game").unwrap();
    let mut selected = select_for_plan(&plan, &config, true);
    selected.worlds = true;
    emit_links(&selected).1
}

#[test]
fn a_canvas_that_names_no_world_shows_the_first_one() {
    let canvases = "      canvas width=10\n      canvas surface=dice() width=10\n";
    let swift = links(r#"{"board": "game-board"}"#, canvases);
    assert!(swift.contains(r#"case 1: return "board""#), "{swift}");
    assert!(swift.contains(r#"case 2: return "dice""#), "{swift}");
    let swift = links(r#"{"world": "game-a", "arena": "game-b"}"#, canvases);
    assert!(swift.contains(r#"case 1: return "arena""#), "{swift}");
}

/// Swift refuses to make a view outside the main actor.
#[test]
fn a_game_without_surfaces_makes_its_view_on_the_main_actor() {
    let swift = links(r#"{"board": "game-board"}"#, "      canvas width=10\n");
    assert!(swift.contains("@MainActor func makeAppWorldView("));
}
