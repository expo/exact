use std::fs;
use std::path::Path;

const OLD: &str = "component App:\n  view:\n      text   \"Hi\"\n";
const NEW: &str = "component App:\n  view:\n    text \"Hi\"\n";

fn fmt(cwd: &Path, args: &[&str]) -> exact_op::Envelope {
    let args: Vec<_> = ["fmt"].iter().chain(args).map(|a| a.to_string()).collect();
    crate::run(&args, cwd)
}

#[test]
fn a_formatted_file_leaves_no_temporary_file() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("app.contract");
    fs::write(&target, OLD).unwrap();
    assert_eq!(fmt(dir.path(), &[]).exit_code, 0);
    assert_eq!(fs::read_to_string(&target).unwrap(), NEW);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_stays_and_its_target_is_formatted() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("shared.contract");
    let link = dir.path().join("app.contract");
    fs::write(&target, OLD).unwrap();
    std::os::unix::fs::symlink("shared.contract", &link).unwrap();
    assert_eq!(fmt(dir.path(), &[]).exit_code, 0);
    assert_eq!(fs::read_to_string(&target).unwrap(), NEW);
    assert_eq!(fs::read_link(&link).unwrap(), Path::new("shared.contract"));
}

/// Two names of one file stay names of one file: the command refuses rather
/// than leave the second name with the old text.
#[cfg(unix)]
#[test]
fn a_file_with_a_second_hard_link_is_refused_and_stays_linked() {
    use std::os::unix::fs::MetadataExt;
    let dir = tempfile::tempdir().unwrap();
    let names = ["app.contract", "other.contract"].map(|name| dir.path().join(name));
    fs::write(&names[0], OLD).unwrap();
    fs::hard_link(&names[0], &names[1]).unwrap();
    let refused = fmt(dir.path(), &[]);
    let [first, second] = names.map(|p| {
        let inode = fs::metadata(&p).unwrap().ino();
        (inode, fs::read_to_string(p).unwrap())
    });
    assert_eq!(first, second);
    assert_eq!(first.1, OLD);
    assert_eq!(refused.exit_code, 1);
    assert_eq!(refused.findings[0].id, "fix.io-failed");
    assert!(refused.findings[0].message.contains("2 hard links"));
}

#[test]
fn a_file_that_cannot_be_read_is_a_wrong_argument() {
    let dir = tempfile::tempdir().unwrap();
    for (args, path) in [
        (&["none.contract"][..], "none.contract"),
        (&[], "app.contract"),
        (&["none.contract", "--check"], "none.contract"),
    ] {
        let out = fmt(dir.path(), args);
        assert_eq!(out.exit_code, 2, "{out:?}");
        assert_eq!(out.findings[0].id, "cli.argument-malformed");
        assert!(out.findings[0].message.contains(path), "{out:?}");
    }
}
