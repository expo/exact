use super::*;

#[test]
#[ignore = "reopens unnamed AppKit windows in a second process"]
fn unnamed_windows() {
    let mut failures = Vec::new();
    for worker in [true, false] {
        let contract = include_str!("restore.contract").replace("oversized", &"x".repeat(16385));
        let home = exercise_list_fixture(
            worker,
            "Restore",
            &contract,
            include_str!("RestoreWindow.swift"),
        );
        for (option, expected) in [
            ("--missing", ""),
            ("--secondaries", ""),
            ("--late", ""),
            ("--finder", ""),
            ("--early-link", ""),
            ("--null", ""),
            ("--empty", ""),
            ("--cancel", ""),
            ("--bad", "missing window record boundary"),
            ("--refused", "invalid window state or stale schema"),
            ("--full", "worker queue is full"),
            ("--large", "exceeds 16 KiB"),
            ("--link", ""),
            ("", ""),
        ] {
            if matches!(option, "--full" | "--empty" | "--null" | "--cancel") && !worker {
                continue;
            }
            let run = launch_window(home.path(), "ListRestore", ["--decode", option]);
            let log = String::from_utf8_lossy(&run.stderr);
            if !run.status.success()
                || !log.contains(expected)
                || (option == "--empty" && log.contains("could not save"))
            {
                failures.push(format!("worker={worker} {option} {} {log}", run.status));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
