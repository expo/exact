use exact_apple_tool::root;
#[path = "../../../../vector/tests/dashes/drawing.rs"]
mod drawing;

/// The fixture's ink comes from the browser: `vector/tests/dashes/pixels.txt`.
#[test]
fn a_stroke_draws_itself_along_a_bound_outline_as_in_the_browser() {
    let plan = contract::compile(drawing::DRAWING).unwrap();
    exact_apple_tool::admit_ios_plan(&plan, &root().join("vector/tests/dashes"), false).unwrap();
    #[cfg(target_os = "macos")]
    compare_with_the_browser();
}

#[cfg(target_os = "macos")]
fn compare_with_the_browser() {
    use super::motion::{catalyst, swift, VIEW};
    use std::{fs, process::Command};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let seeds = drawing::write(path);
    let source = |name: &str| fs::read_to_string(swift(&format!("vectors/swift/{name}"))).unwrap();
    let shift = "layer.shift(to: shape.phase(value) * layer.dashUnit, timing, by: animation)";
    // A new offset draws new geometry, too close to the old one to see.
    let again =
        format!("{shift}; layer.path = layer.path!.copy(using: [CGAffineTransform(translationX: value / 1e6, y: 0)])");
    let faults = [
        ("", ""),
        // A new outline keeps the length of the one before it.
        (
            "let length = outline.length",
            "let length = dashUnit == dashScale ? outline.length : dashUnit / dashScale * s.pathLength!",
        ),
        // A length a little too short starts the next dash at the end of the outline.
        ("length * 1.00001", "length * 0.98"),
        ("let dashScale: CGFloat = 64", "let dashScale: CGFloat = 1"),
        ("width * dashScale : width", "width : width"),
        (shift, ""),
        (shift, &again),
    ];
    let builds: Vec<_> = (0..faults.len())
        .map(|i| {
            let (from, to) = faults[i];
            let folder = path.join(format!("fault{i}"));
            fs::create_dir(&folder).unwrap();
            let mut found = false;
            let mut sources = VIEW
                .map(|name| {
                    let text = source(name);
                    found |= text.contains(from);
                    let file = folder.join(format!("{name}.swift"));
                    fs::write(&file, text.replacen(from, to, 1)).unwrap();
                    file
                })
                .to_vec();
            assert!(found, "{from}");
            sources.push(root().join("vector/tests/dashes/Dashes.swift"));
            catalyst(&folder, &sources).spawn().unwrap()
        })
        .collect();
    for (i, mut build) in builds.into_iter().enumerate() {
        assert!(build.wait().unwrap().success());
        let seeds = if i == 0 { seeds } else { 0 };
        let drawn = Command::new(path.join(format!("fault{i}/draw")))
            .arg(seeds.to_string())
            .current_dir(path)
            .status()
            .unwrap();
        assert_eq!(drawn.success(), i == 0, "{:?}", faults[i]);
    }
}
