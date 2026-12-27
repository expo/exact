use super::*;

const SOURCE: &str = r#"component App:
  state log = ""
  action pressed(e: MouseEvent):
    log = `${e.target}[${e.pointerType}]${e.shiftKey ? " shift" : ""}${e.getModifierState("CapsLock") ? " caps" : ""}${e.getModifierState("NumLock") ? " num" : ""}${e.defaultPrevented}`
  view:
    column:
      button id="save" testId="save" aria-label="Save" press=pressed appearance="none" width=200 height=100 box-sizing="border-box" border-width=4 border-color="red" border-style="solid" padding=0:
        column width=192 height=92:
          view id="left" width=60 height=40
          view width=60 height=40 id="under":
            view width=30 height=20
          view id="deaf" width=60 height=12 pointer-events="none"
      text log testId="log"
"#;

/// The host gives a point of the border box, or none for a key.
#[test]
fn a_press_names_the_nearest_id_from_the_innermost_element_out_and_its_pointer() {
    let plan = contract::compile(SOURCE).unwrap();
    let mut engine = exact_core_engine::CoreEngine::new(&plan, 1, host(VIEWPORT)).unwrap();
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    present(&mut engine, &mut scene);
    let [save, log] = ["save", "log"].map(|id| find(&mut engine, id).unwrap());
    for (at, flags, expected) in [
        (Some([10., 10.]), 0, "left[mouse]false"),
        (Some([10., 50.]), 16 | 1, "under[touch] shiftfalse"),
        (Some([60., 60.]), 32 | 64, "under[pen] capsfalse"),
        (Some([10., 90.]), 128, "save[mouse] numfalse"),
        (Some([150., 10.]), 192, "save[mouse] caps numfalse"),
        (None, 0, "save[]false"),
    ] {
        let press = at.map(|border| {
            let release = exact_engine_api::MouseRelease {
                client: border,
                border: Some(border),
                modifiers: flags,
                detail: 1,
            };
            release.press(save)
        });
        engine.post(press.unwrap_or(Event::Press { node: save }));
        assert_eq!(engine.run(), Verdict::Accepted);
        present(&mut engine, &mut scene);
        assert_eq!(scene.row::<Text>(log).unwrap().1, expected);
    }
    let unknown = exact_engine_api::MouseRelease {
        client: [1.; 2],
        border: None,
        modifiers: 48,
        detail: 1,
    };
    assert!(!unknown.valid());
}
