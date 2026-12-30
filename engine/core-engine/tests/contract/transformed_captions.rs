use super::*;

struct Button {
    engine: exact_core_engine::CoreEngine,
    scene: Snapshot,
    node: u32,
}

/// A button whose captions turn to uppercase when it is pressed.
fn open(attributes: &str, captions: &[&str]) -> Button {
    let captions: String = captions
        .iter()
        .map(|text| format!("\n        text \"{text}\""))
        .collect();
    let plan = contract::compile(&format!(
        r#"component App:
  state loud = false
  action shout:
    loud = true
  view:
    column align-items="flex-start" text-transform=(loud ? "uppercase" : "none"):
      button press=shout {attributes}:{captions}
"#
    ))
    .unwrap();
    let mut engine = exact_core_engine::CoreEngine::new(&plan, 1, host(sample(480.))).unwrap();
    engine.set_native_button_sizing(true);
    engine.open("/").unwrap();
    let mut scene = Snapshot::default();
    present(&mut engine, &mut scene);
    let node = scene.item(scene.tables().roots[0]).unwrap().children[0];
    Button {
        engine,
        scene,
        node,
    }
}

impl Button {
    fn size(&self) -> [f32; 2] {
        let node = self.scene.item(self.node).unwrap().node;
        [node.width, node.height]
    }

    fn press(&mut self) {
        let press = Event::Press { node: self.node };
        assert_eq!(self.engine.post(press), Verdict::Queued);
        assert_eq!(self.engine.run(), Verdict::Accepted);
        present(&mut self.engine, &mut self.scene);
    }
}

/// An uppercase `ß` is two letters, so the case changes the width.
#[test]
fn a_native_button_measures_its_captions_in_the_case_it_shows() {
    const STACKED: &str = r#"flex-direction="column""#;
    for (attributes, captions) in [
        ("", &["Straße"][..]),
        ("", &["Maß", "Straße"]),
        (STACKED, &["Straße", "Maß"]),
        (STACKED, &["Maß", "Straße"]),
        (r#"-exact-sizing-titles=["Straße"]"#, &["Maß"]),
    ] {
        let mut button = open(attributes, captions);
        let plain = button.size();
        button.press();
        let written: Vec<_> = captions.iter().map(|text| text.to_uppercase()).collect();
        let written: Vec<_> = written.iter().map(String::as_str).collect();
        let upper = open(&attributes.replace("Straße", "STRASSE"), &written).size();
        assert!(plain[0] < upper[0]);
        assert_eq!(button.size(), upper, "{attributes} {captions:?}");
    }
}
