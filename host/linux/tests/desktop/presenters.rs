//! What the installed presenters tell the build about themselves.
use exact_linux_api::{delivery::package, videos, Provider};
use std::process::Command;

/// The build copies a presenter for an app with a video only if its answer names the player.
#[test]
fn the_presenters_name_the_player_that_they_link() {
    for (program, protocol) in [
        (
            env!("CARGO_BIN_EXE_exact-linux-activities"),
            Provider::Activities.protocol(),
        ),
        (
            env!("CARGO_BIN_EXE_exact-linux-activity-queries"),
            Provider::ActivityQueries.protocol(),
        ),
        (
            env!("CARGO_BIN_EXE_exact-linux-regions"),
            Provider::Regions.protocol(),
        ),
        (
            env!("CARGO_BIN_EXE_exact-linux-updates"),
            package::protocol(),
        ),
    ] {
        let out = Command::new(program).arg("--protocol").output().unwrap();
        let answer = String::from_utf8(out.stdout).unwrap();
        let parts = answer.trim().strip_prefix(&protocol);
        assert!(
            parts.is_some_and(|parts| parts.contains(videos::PART)),
            "{program}: {answer}"
        );
    }
}
