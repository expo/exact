use std::path::Path;

#[track_caller]
pub(crate) fn run_at(dir: impl AsRef<Path>, script: &str) {
    let out = std::process::Command::new("node")
        .args(["--input-type=module", "-e", script])
        .current_dir(dir)
        .output()
        .expect("run the module with Node");
    assert!(
        out.status.success(),
        "Node exited with {}\nstdout: {}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
