use super::*;

#[test]
#[ignore = "compares grouped section labels with an inset-grouped table on iOS"]
fn grouped_labels_follow_the_system_table() {
    let apple = repo_root().join("apple");
    let tmp = tempfile::tempdir().unwrap();
    let harness = tmp.path().join("Harness.swift");
    let worker = tmp.path().join("Worker.swift");
    let source = fs::read_to_string(apple.join("worker/CoreTextMeasure.swift")).unwrap();
    let host = source
        .find("private final class WorkerHostAssocKey")
        .unwrap();
    let hooks = source
        .find("@inline(__always) private func workerLabelText")
        .unwrap();
    let lines = fs::read_to_string(apple.join("worker/NormalLine.swift")).unwrap();
    let cache = "extension WorkerCoreTextMeasurer { var cachedLabels: Int { labels.count } }";
    fs::write(
        &worker,
        [&source[..host], &source[hooks..], &lines, cache].join("\n"),
    )
    .unwrap();
    let shared = HARNESS.split_once("@main").unwrap().0.replace(
        "func platformFont(_ id: UInt32) -> UIFont { font }",
        "func platformFont(_ id: UInt32) -> UIFont { styledFont(id, font) }",
    );
    fs::write(&harness, shared).unwrap();
    let bin = tmp.path().join("sections");
    compile_swift(
        &[
            &harness,
            &worker,
            &apple.join("fonts/AtomPill.swift"),
            &apple.join("fonts/NoAtomPress.swift"),
            &apple.join("fonts/ShownWords.swift"),
            &apple.join("fonts/RunRoom.swift"),
            &apple.join("fonts/NormalBox.swift"),
            &apple.join("fonts/NormalLine.swift"),
            &apple.join("fonts/GroupedLabel.swift"),
            &apple.join("text-size/TextSizeCategory.swift"),
            &apple.join("swift/TextMeasurement.swift"),
            &apple.join("swift/FittingWidth.swift"),
            &apple.join("swift/TextMeasureTypography.swift"),
            &apple.join("swift/Typography.swift"),
            &apple.join("swift/TextStyle.swift"),
            &apple.join("tool/tests/typography/GroupedLabels.swift"),
        ],
        &bin,
    );
    let sim = Simulator::fresh_named("grouped-labels").unwrap();
    for category in ["large", "accessibility-extra-extra-extra-large"] {
        simctl(&["ui", &sim.id, "content_size", category]).unwrap();
        let readings = simctl(&["spawn", &sim.id, bin.to_str().unwrap(), category]).unwrap();
        eprintln!("{readings}");
        assert!(readings.contains("PASS"), "{readings}");
    }
}
