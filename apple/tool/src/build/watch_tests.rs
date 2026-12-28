use super::*;

#[test]
fn the_watch_app_names_its_iphone_app() {
    let mut phone = PlistOptions::minimal("dev.exact.workout", "Workout");
    phone.short_version = "2.1".into();
    phone.build_version = "7".into();
    phone.languages = vec!["ja".into(), "en".into()];
    for (simulator, supported) in [(true, "WatchSimulator"), (false, "WatchOS")] {
        let info = info(&phone, &platform(simulator));
        for (key, value) in [
            ("CFBundleIdentifier", "dev.exact.workout.watchkitapp"),
            ("WKCompanionAppBundleIdentifier", "dev.exact.workout"),
            ("CFBundleShortVersionString", "2.1"),
            ("CFBundleVersion", "7"),
            ("CFBundleDevelopmentRegion", "ja"),
        ] {
            assert_eq!(info[key], value, "{key}");
        }
        assert_eq!(info["CFBundleSupportedPlatforms"], json!([supported]));
        assert_eq!(info["CFBundleLocalizations"], json!(phone.languages));
    }
    let bundle = Path::new("out/Workout.app");
    assert_eq!(path(bundle), Path::new("Watch/Workout.app"));
}

#[test]
#[ignore = "links the watch simulator product with Xcode"]
fn caltrain_watch_product() {
    let app = root().join("apps/caltrain");
    let entry = contract::Manifest::read(&app)
        .unwrap()
        .watch()
        .unwrap()
        .unwrap();
    let phone = PlistOptions::minimal("com.exact.caltrain", "Caltrain");
    let product = plan(&app, &entry).unwrap();
    let plain = tempfile::tempdir().unwrap();
    fs::copy(app.join("app.json"), plain.path().join("app.json")).unwrap();
    fs::write(plain.path().join(&entry.source), STATIONS_TITLE).unwrap();
    let control = plan(plain.path(), &entry).unwrap();
    for (dir, selected, linked) in [
        ("target/caltrain-watch", control, false),
        ("target/caltrain-query-watch", product, true),
    ] {
        let out = &Path::new("../..").join(dir);
        let archive = selected.query_archive(true, &out.join("work")).unwrap();
        let bundle = for_host(&entry, &selected, &phone, out, archive).unwrap();
        let bytes = fs::read(bundle.join(&phone.executable_name)).unwrap();
        let stop = b"Mountain View";
        assert_eq!(bytes.windows(stop.len()).any(|s| s == stop), linked);
    }
}

const STATIONS_TITLE: &str =
    "component CaltrainWatch:\n  view:\n    column gap=8:\n      text \"Stations\"\n";

#[test]
fn only_an_app_query_selects_the_data_crate() {
    let app = root().join("apps/caltrain");
    let entry = contract::Manifest::read(&app)
        .unwrap()
        .watch()
        .unwrap()
        .unwrap();
    let product = plan(&app, &entry).unwrap();
    assert_eq!(product.queries.unwrap().package, "caltrain-data");

    let scratch = tempfile::tempdir().unwrap();
    let dir = scratch.path();
    fs::copy(app.join("app.json"), dir.join("app.json")).unwrap();
    let source = dir.join(&entry.source);
    fs::copy(app.join(&entry.source), &source).unwrap();
    let errors = compile(dir, &entry).err().unwrap();
    assert!(errors.iter().any(|e| e.id == "watch-unanswered"
        && e.message.contains("`station`")
        && e.message.contains("watch.sync")));

    fs::write(source, STATIONS_TITLE).unwrap();
    assert!(plan(dir, &entry).unwrap().queries.is_none());
}
