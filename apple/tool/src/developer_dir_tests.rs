use super::*;

#[test]
fn a_versioned_xcode_bundle_or_its_developer_directory_has_the_sdk() {
    let tmp = tempfile::tempdir().unwrap();
    let bundle = tmp.path().join("Xcode-Beta.app");
    let developer = bundle.join("Contents/Developer");
    let sdks = developer.join("Platforms/MacOSX.platform/Developer/SDKs");
    std::fs::create_dir_all(&sdks).unwrap();
    assert!(!has_sdk(&bundle, "MacOSX"));
    std::fs::create_dir(sdks.join("MacOSX.sdk")).unwrap();
    for dir in [bundle, developer.clone()] {
        assert!(has_sdk(&dir, "MacOSX") && !has_sdk(&dir, "iPhoneOS"));
        assert_eq!(contents(dir.clone()), developer);
        assert!(mac_tools(dir)
            .iter()
            .all(|file| file.starts_with(&developer)));
    }
}

#[cfg(unix)]
#[test]
fn the_variable_then_the_xcode_select_link_choose_the_directory() {
    use Source::*;
    let tmp = tempfile::tempdir().unwrap();
    let (link, tools) = (tmp.path().join("link"), tmp.path().join("CommandLineTools"));
    let chosen = |variable: Option<&str>| select(variable.map(Into::into), &link);
    assert_eq!(chosen(None), (XCODE.into(), Default));
    // A dangling link still names the directory it selects.
    std::os::unix::fs::symlink(&tools, &link).unwrap();
    for variable in [None, Some("")] {
        let (dir, source) = chosen(variable);
        assert_eq!((dir.as_path(), source), (link.as_path(), XcodeSelect));
        assert_eq!(shown(dir, source), tools);
    }
    let (dir, source) = chosen(Some(link.to_str().unwrap()));
    assert_eq!(source, Environment);
    assert_eq!(shown(dir, source), link);
}
