//! `host.android.carAppService`: what the build writes and what the base class lets through.
use super::tools;
use crate::link_fixture::ran_apart;
use crate::native_views::sdk_tests::linked_manifest;
use std::fs;
use std::path::{Path, PathBuf};

const SERVICE: &str = "package com.example.charge

import androidx.car.app.Session
import dev.exact.car.PoiCarAppService

var sessions = 0

class ChargeCarService : PoiCarAppService() {
    override fun onCreateSession(): Session {
        sessions += 1
        return Session()
    }
}
";

fn app(root: &Path) -> exact_plan::Plan {
    let android = root.join("modules/stations/android");
    fs::create_dir_all(&android).unwrap();
    fs::write(
        root.join("modules/stations/module.contract"),
        "module:\n  async read() -> string\n",
    )
    .unwrap();
    fs::write(
        android.join("Stations.kt"),
        "package exact.local.stations\n",
    )
    .unwrap();
    fs::write(android.join("ChargeCarService.kt"), SERVICE).unwrap();
    fs::write(
        root.join("app.contract"),
        "component App:\n  view:\n    text \"Charge\"\n",
    )
    .unwrap();
    declare(root, "POI");
    contract::compile_path(&root.join("app.contract")).unwrap()
}

/// Write app.json with a service of `category`, or without one.
fn declare(root: &Path, category: &str) {
    let service = if category.is_empty() {
        String::new()
    } else {
        format!(
            r#","host":{{"android":{{"carAppService":{{"name":"com.example.charge.ChargeCarService","category":"{category}","minCarApiLevel":2}}}}}}"#
        )
    };
    let json = format!(
        r#"{{"app":{{"id":"com.example.charge","name":"Charge"}},"packages":["local/stations"],"link":["local/stations"]{service}}}"#
    );
    fs::write(root.join("app.json"), json).unwrap();
}

/// Put a library with this class beside the Kotlin of the module.
fn library(root: &Path, jar: &[u8]) {
    let manifest = br#"<manifest package="androidx.car.app"/>"#;
    let aar = crate::hybrid_fixture::zip(
        &[
            ("AndroidManifest.xml", manifest, 0),
            ("classes.jar", jar, 0),
        ],
        false,
        None,
    );
    fs::write(root.join("modules/stations/android/car.aar"), aar).unwrap();
}

#[test]
fn a_car_service_needs_its_library_and_stays_the_only_open_component() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let plan = app(root);
    let check = || crate::check_manifests(&plan, root, 29);
    let error = check().unwrap_err();
    assert!(
        error.contains("com.example.charge.ChargeCarService")
            && error.contains("androidx.car.app:app-projected"),
        "{error}"
    );
    let class = "androidx/car/app/CarAppService.class";
    library(
        root,
        &crate::hybrid_fixture::zip(&[(class, b"class", 0)], false, None),
    );
    check().unwrap();

    // Neither the module nor the app can open another service.
    let open = r#"<manifest xmlns:android="http://schemas.android.com/apk/res/android"><application><service android:name="exact.local.stations.Other" android:exported="true"/></application></manifest>"#;
    for folder in ["modules/stations/android", "android"] {
        fs::create_dir_all(root.join(folder)).unwrap();
        let file = root.join(folder).join("AndroidManifest.xml");
        fs::write(&file, open).unwrap();
        let error = check().unwrap_err();
        assert!(
            error.contains("exact.local.stations.Other")
                && error.contains("exported without a permission"),
            "{error}"
        );
        fs::remove_file(file).unwrap();
    }

    fs::remove_file(root.join("modules/stations/android/car.aar")).unwrap();
    // Before Gradle runs, the lockfile names the library.
    let sdk = root.join("modules/stations/android/SDK");
    fs::create_dir(&sdk).unwrap();
    fs::write(sdk.join("build.gradle"), "").unwrap();
    for (row, found) in [("app-testing", false), ("app", true)] {
        let lock = format!("androidx.car.app:{row}:1.7.0=releaseRuntimeClasspath\n");
        fs::write(sdk.join("gradle.lockfile"), lock).unwrap();
        assert_eq!(check().is_ok(), found, "{row}");
    }
}

#[test]
#[ignore = "requires the Android SDK, Kotlin and Java 17 or newer"]
fn a_car_service_answers_only_car_hosts() {
    if ran_apart(
        "native_views_tests::car_tests::a_car_service_answers_only_car_hosts",
        "com.example.charge",
    ) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/native_views_tests/car");
    let jdk = tools::Jdk::resolve(&["java", "javac"]);
    let (kotlinc, stdlib) = tools::kotlin(&jdk);
    let compile = |sources: &[PathBuf], classpath: &[&Path], out: &Path| {
        let output = kotlinc()
            .args(["-jvm-target", "17", "-no-stdlib", "-no-reflect", "-cp"])
            .arg(std::env::join_paths(classpath).unwrap())
            .args(sources)
            .arg("-d")
            .arg(out)
            .output()
            .unwrap();
        let said = tools::diagnostic(&output.stderr);
        if output.status.success() {
            Ok(())
        } else {
            Err(said)
        }
    };
    let sources = |names: &[&str]| -> Vec<_> { names.iter().map(|n| fixtures.join(n)).collect() };

    let doubles = dir.join("doubles");
    let files = [
        "Android.kt",
        "Content.kt",
        "Packages.kt",
        "Os.kt",
        "Log.kt",
        "Validator.kt",
    ];
    compile(&sources(&files), &[&stdlib], &doubles).unwrap();
    let output = jdk
        .command("javac")
        .args(["-d", "doubles", "-cp", "doubles"])
        .args(sources(&["CarAppService.java", "Session.java"]))
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        tools::diagnostic(&output.stderr)
    );
    let class = |name: &str| fs::read(doubles.join(name)).unwrap();
    let entries = ["CarAppService", "CarAppService$1", "Session"].map(|name| {
        let entry = format!("androidx/car/app/{name}.class");
        let bytes = class(&entry);
        (entry, bytes)
    });
    let entries = entries
        .each_ref()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice(), 0));
    let jar = crate::hybrid_fixture::zip(&entries, false, None);

    let root = dir.join("app");
    let plan = app(&root);
    library(&root, &jar);
    let stage = |name: &str| {
        let out = dir.join(name);
        crate::stage_android_native_views(&plan, &root, &out).unwrap();
        let xml = fs::read_to_string(out.join("AndroidManifest.xml")).unwrap();
        (out, xml)
    };
    let (staged, xml) = stage("staged");
    let tree = linked_manifest(&staged, "com.example.charge");
    assert!(tree.contains("ChargeCarService"), "{tree}");
    let apk = fs::read(staged.join("app.apk")).unwrap();
    let descriptor = b"res/xml/automotive_app_desc.xml";
    assert!(apk.windows(descriptor.len()).any(|name| name == descriptor));

    // Without the key, the manifest differs in these rows alone.
    declare(&root, "");
    let (plain, without) = stage("plain");
    let rows = [
        r#"<uses-permission android:name="androidx.car.app.MAP_TEMPLATES" />
    "#,
        r#"<service android:name="com.example.charge.ChargeCarService" android:exported="true"><intent-filter><action android:name="androidx.car.app.CarAppService"/><category android:name="androidx.car.app.category.POI"/></intent-filter></service>"#,
        r#"<meta-data android:name="com.google.android.gms.car.application" android:resource="@xml/automotive_app_desc"/><meta-data android:name="androidx.car.app.minCarApiLevel" android:value="2"/>
"#,
    ];
    let rest = rows.iter().fold(xml, |xml, row| {
        assert_eq!(xml.matches(row).count(), 1, "{row}\n{xml}");
        xml.replace(row, "")
    });
    assert_eq!(rest, without);
    assert!(!plain.join("PoiCarAppService.kt").exists());
    for (category, permission) in [
        ("NAVIGATION", Some("androidx.car.app.NAVIGATION_TEMPLATES")),
        ("WEATHER", None),
    ] {
        declare(&root, category);
        let (_, xml) = stage(category);
        assert!(xml.contains(&format!("androidx.car.app.category.{category}")));
        assert_eq!(xml.contains("_TEMPLATES"), permission.is_some(), "{xml}");
        assert!(permission.is_none_or(|name| xml.contains(name)), "{xml}");
    }

    // The staged library comes first, with the `onBind` that the base class overrides.
    let jars = fs::read_dir(&staged).unwrap().map(|e| e.unwrap().path());
    let library = jars
        .filter(|p| p.extension().is_some_and(|e| e == "jar"))
        .find(|p| p.file_stem().unwrap().len() == 64)
        .unwrap();
    let classpath = [library.as_path(), &doubles, &stdlib];
    let build = |service: &str, out: &str| {
        let file = dir.join(format!("{out}.kt"));
        fs::write(&file, service).unwrap();
        let mut files = sources(&["Main.kt"]);
        files.extend([
            staged.join("PoiCarAppService.kt"),
            staged.join("release.kt"),
            file,
        ]);
        compile(&files, &classpath, &dir.join(out))
    };
    let validator = SERVICE.replace(
        "    override fun onCreateSession",
        "    override fun createHostValidator() = androidx.car.app.validation.HostValidator.ALLOW_ALL_HOSTS_VALIDATOR\n    override fun onCreateSession",
    );
    let bare = SERVICE.replace(
        "class ChargeCarService : PoiCarAppService()",
        "abstract class Unused : PoiCarAppService()\nclass ChargeCarService : androidx.car.app.CarAppService()",
    ).replace(
        "    override fun onCreateSession",
        "    override fun createHostValidator() = androidx.car.app.validation.HostValidator.ALLOW_ALL_HOSTS_VALIDATOR\n    override fun onCreateSession",
    );
    std::thread::scope(|scope| {
        let build = &build;
        let main = scope.spawn(move || build(SERVICE, "main").unwrap());
        for (service, out, words) in [
            (&validator, "validator", ["createHostValidator", "final"]),
            (&bare, "bare", ["ChargeCarService", "PoiCarAppService"]),
        ] {
            scope.spawn(move || {
                let error = build(service, out).unwrap_err();
                assert!(words.iter().all(|word| error.contains(word)), "{error}");
            });
        }
        main.join().unwrap();
    });
    let mut run = jdk.command("java");
    let main = dir.join("main");
    run.arg("-cp")
        .arg(std::env::join_paths([&main, &library, &doubles, &stdlib]).unwrap());
    let output = run.arg("MainKt").output().unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        said.contains("car passed"),
        "{said}{}",
        tools::diagnostic(&output.stderr)
    );
}
