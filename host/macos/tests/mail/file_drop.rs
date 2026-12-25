#[test]
#[ignore = "drops files from a private pasteboard on a scrolled target of a release app"]
fn finder_files_on_a_scrolled_target_on_appkit() {
    for worker in [false, true] {
        super::exercise_list_fixture(
            worker,
            "FileDrop",
            include_str!("file-drop.contract"),
            concat!(
                include_str!("../FileDrag.swift"),
                "\n",
                include_str!("FileDropWindow.swift")
            ),
        );
    }
}
