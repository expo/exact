//! The `loadModel` and `unloadModel` that the game of a Linux window answers (LLP 1183.007 L6).
use super::api;
use exact_plan::Plan;
use std::path::Path;

/// Refuses a call that no game of the window can answer.
pub(super) fn check(root: &Path, plan: &Plan) -> Result<(), String> {
    let game = || api::provided(&contract::Manifest::read(root)?.json);
    exact_plan_analysis::arguments::model_call(plan, "linux", |call, canvas| {
        if canvas != "world" {
            return Err(format!(
                "A Linux window loads models into a game that Exact provides, on the canvas surface=world(). Write \"world\" in place of \"{canvas}\" in {call}, or leave {call} out of the Linux entry."
            ));
        }
        if game()?.is_some_and(|game| game.descriptor().models) {
            return Ok(());
        }
        Err(format!(
            "{call} needs a Linux game with places for models, and an app's own game has none on Linux. Name \"exact-game-animated-preview\" alone under worlds in app.json, as \"world\", or leave {call} out of the Linux entry."
        ))
    })
    .map(drop)
}

#[cfg(test)]
mod tests {
    use super::super::compile;
    use std::fs;

    const PAGE: &str = r#"component App:
  mutation model as shape bool
  action clear:
    send model = unloadModel("world", "stage")
  view:
    canvas surface=world() width="100%" height="100%":
      button "Clear" press=clear
"#;

    #[test]
    fn a_build_refuses_a_call_that_its_game_cannot_answer() {
        let app = tempfile::tempdir().unwrap();
        let build = |page: &str, worlds: &str| {
            let id = r#""app": {"id": "org.example.preview", "name": "Preview"}"#;
            fs::write(app.path().join("app.json"), format!("{{{id}{worlds}}}")).unwrap();
            fs::write(app.path().join("app.contract"), page).unwrap();
            compile(app.path(), false, None).map(drop)
        };
        let preview = r#", "worlds": {"world": "exact-game-animated-preview"}"#;
        build(PAGE, preview).unwrap();
        let renamed = PAGE.replace("world", "stage");
        let why = build(&renamed, preview).unwrap_err();
        assert!(
            why.contains(r#"Write "world" in place of "stage""#),
            "{why}"
        );
        let named = |game: &str| format!(r#", "worlds": {{"world": "{game}"}}"#);
        let two = r#", "worlds": {"world": "exact-game-animated-preview", "arena": "my-game"}"#;
        for worlds in [
            "".into(),
            named("chronobounce"),
            named("my-game"),
            two.into(),
        ] {
            let why = build(PAGE, &worlds).unwrap_err();
            assert!(why.contains("needs a Linux game with places"), "{why}");
        }
    }

    /// The window with a collection, and the one without.
    #[test]
    fn each_window_asks_an_own_game_for_motion() {
        let app = tempfile::tempdir().unwrap();
        let manifest = r#"{"app": {"id": "org.example.game", "name": "Game"}, "worlds": {"arena": "my-game"}}"#;
        fs::write(app.path().join("app.json"), manifest).unwrap();
        let page = r#"type Note = { id: string }
collection notes: Note key id origin:
  order (id)
component App:
  mutation answer as shape string
  action ask:
    send answer = requestPermission("accelerometer", "arena")
  view:
    column:
      canvas surface=arena() width=100 height=40
      button "Shake" press=ask
      list virtualized=true height=200 estimated-item-height=48:
        for note in notes:
          text note.id height=48
"#;
        let alone = &page[page.find("component").unwrap()..page.find("      list").unwrap()];
        for page in [page, alone] {
            fs::write(app.path().join("app.contract"), page).unwrap();
            compile(app.path(), false, None).map(drop).unwrap();
        }
    }
}
