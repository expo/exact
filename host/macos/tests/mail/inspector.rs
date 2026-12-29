use super::exercise_list_fixture;

pub(super) fn exercise_inspector(worker: bool) {
    // A hierarchy reader selects a different resize path from a plain window.
    let source = include_str!("inspector.contract");
    let plain = source
        .lines()
        .filter(|line| {
            !line.contains("exactNativeChain(")
                && !line.contains("exactGeometry(")
                && !line.contains("firstTop(chain)")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let padded = source.replace(
        r#"list id="info-list" padding-bottom=(spacing == 2 ? 84 : 0)"#,
        r#"list id="info-list" padding-bottom="min(20px, var(--exact-safe-area-inset-bottom, 0px))""#,
    );
    for (contract, chain, pays) in [
        (source, true, false),
        (plain.as_str(), false, false),
        (padded.as_str(), true, true),
    ] {
        let window = include_str!("InspectorWindow.swift");
        exercise_list_fixture(
            worker,
            "Inspector",
            contract,
            &format!("private let checksChain = {chain}\nprivate let padded = {pays}\n{window}"),
        );
    }
}
