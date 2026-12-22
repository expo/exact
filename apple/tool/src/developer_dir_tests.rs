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
    std::fs::write(sdks.join("MacOSX.sdk/SDKSettings.plist"), "").unwrap();
    for dir in [bundle, developer.clone()] {
        assert!(has_sdk(&dir, "MacOSX") && !has_sdk(&dir, "iPhoneOS"));
        assert_eq!(contents(dir.clone()), developer);
        assert_eq!(
            mac_tools(dir).unwrap(),
            [
                "Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk/SDKSettings.plist",
                "Toolchains/XcodeDefault.xctoolchain/usr/bin/swiftc",
                "Toolchains/XcodeDefault.xctoolchain/usr/bin/swift-frontend",
                "Toolchains/XcodeDefault.xctoolchain/usr/bin/clang",
            ]
            .map(|file| developer.join(file))
        );
    }
}

#[cfg(unix)]
#[test]
fn command_line_tools_are_identified_by_every_sdk_they_hold() {
    let tmp = tempfile::tempdir().unwrap();
    let tools = tmp.path().join("CommandLineTools");
    let record = |sdk: &str| tools.join("SDKs").join(sdk).join("SDKSettings.plist");
    let add = |sdk: &str| {
        std::fs::create_dir_all(tools.join("SDKs").join(sdk)).unwrap();
        std::fs::write(record(sdk), sdk).unwrap();
    };
    let compilers = ["swiftc", "swift-frontend", "clang"];
    let compilers = compilers.map(|name| tools.join("usr/bin").join(name));
    let expected = |sdks: &[&str]| {
        let mut files: Vec<_> = sdks.iter().map(|sdk| record(sdk)).collect();
        files.extend(compilers.clone());
        files
    };
    assert_eq!(mac_tools(tools.clone()), None);
    add("MacOSX26.5.sdk");
    let link = |to: &str, name: &str| {
        std::os::unix::fs::symlink(to, tools.join("SDKs").join(name)).unwrap()
    };
    link("MacOSX26.5.sdk", "MacOSX.sdk");
    link("removed.sdk", "MacOSX15.sdk");
    let older = expected(&["MacOSX.sdk", "MacOSX26.5.sdk"]);
    assert_eq!(mac_tools(tools.clone()).unwrap(), older);
    // xcrun takes the newer SDK even while MacOSX.sdk names the older one.
    add("MacOSX27.3.sdk");
    let both = expected(&["MacOSX.sdk", "MacOSX26.5.sdk", "MacOSX27.3.sdk"]);
    assert_eq!(mac_tools(tools.clone()).unwrap(), both);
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
