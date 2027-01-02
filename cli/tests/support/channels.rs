use super::super::{validate, Scratch};
use super::{
    blob, common::schema, encode_hex, now, release_record, HostSession, PriorTermination, STATE,
};
use exact_apple_tool::build::delivery::{record, NO_VECTORS};
use exact_delivery::{
    host::SignedUpdateMetadata, prepare::IOS_PICTURES, BundleManifest, ANDROID_APK_PICTURES,
    ANDROID_HOST, ANDROID_PICTURES, FEATURE_HOSTS,
};
use exact_op::{Envelope, Verdict};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

enum Product<'a> {
    Android,
    AndroidPictures,
    Ios,
    Pictures,
    Fixed,
    Script(&'a [u8], Option<bool>),
}

const PUSH: &str = "push --channel production";
const CHANNEL: &str = "channels/production";
const ORIGIN: &str = "channels/production/origin";

fn run(dir: &Path, command: &str) -> Envelope {
    let args = command
        .split_whitespace()
        .map(String::from)
        .collect::<Vec<_>>();
    exact_cli::run(&args, dir)
}

fn pass(dir: &Path, command: &str) -> Envelope {
    let out = run(dir, command);
    assert_eq!(out.verdict, Verdict::Pass, "{command}: {:?}", out.findings);
    let op = exact_cli::operation(out.verb.as_ref().unwrap()).unwrap();
    for (schema, value) in [
        (exact_cli::schema::input(op), out.receipt.input.clone()),
        (
            exact_cli::schema::output(op),
            serde_json::to_value(&out).unwrap(),
        ),
    ] {
        let errors = validate(&schema, &value);
        assert!(errors.is_empty(), "{errors:?}");
    }
    out
}

fn plan(text: &str) -> Vec<u8> {
    contract::compile(&format!("component App:\n  view:\n    text \"{text}\"\n"))
        .unwrap()
        .encode()
}

fn named_plan(id: &str, text: &str) -> Vec<u8> {
    let mut plan = exact_plan::Plan::decode(&plan(text)).unwrap();
    plan.app_id = id.to_owned();
    plan.encode()
}

fn digest(bytes: &[u8]) -> String {
    encode_hex(blob(bytes).sha256)
}

fn manifest(dir: &Path, plan: &[u8], abi: u32, target: &str) -> BundleManifest {
    fs::create_dir_all(dir.join("blobs")).unwrap();
    let mut assets = vec![("evolution.json", STATE)];
    if target == "ios-arm64" {
        assets.extend([("hello.plan", plan), ("vectors.bin", NO_VECTORS.as_slice())]);
    } else {
        assets.push(("app.plan", plan));
    }
    for (_, data) in &assets {
        fs::write(dir.join("blobs").join(digest(data)), data).unwrap();
    }
    let mut manifest = BundleManifest {
        target: target.to_string(),
        runtime_abi: abi,
        plan_format: exact_plan::FORMAT_VERSION,
        grants: Default::default(),
        linked_capabilities: Default::default(),
        schema: schema(),
        assets: assets
            .into_iter()
            .map(|(name, data)| (name.to_owned(), blob(data)))
            .collect(),
        plan_requirements: None,
    };
    if target == "android-arm64" {
        manifest.linked_capabilities.insert(ANDROID_HOST.into());
        manifest
            .linked_capabilities
            .extend(FEATURE_HOSTS[1].plan_files(&manifest.assets));
    }
    manifest
}

fn write_manifest(dir: &Path, manifest: &BundleManifest) -> String {
    let bytes = serde_json::to_vec(manifest).unwrap();
    fs::write(dir.join("manifest.json"), &bytes).unwrap();
    digest(&bytes)
}

fn add_script(dir: &Path, payload: &mut BundleManifest, bytes: &[u8]) {
    fs::write(dir.join("blobs").join(digest(bytes)), bytes).unwrap();
    payload.assets.insert("app.ibc".into(), blob(bytes));
}

fn candidate(dir: &Path, revision: &str) {
    let path = dir.join(CHANNEL).join("ios-arm64");
    let manifest = manifest(&path, &plan(revision), 1, "ios-arm64");
    approve(dir, revision, &[manifest]);
}

fn approve(dir: &Path, revision: &str, manifests: &[BundleManifest]) {
    let channel = dir.join(CHANNEL);
    let mut approval = json!({"commit":revision, "manifests":{}});
    for candidate in manifests {
        let sha = write_manifest(&channel.join(&candidate.target), candidate);
        approval["manifests"][&candidate.target] = json!(sha);
    }
    fs::write(channel.join("release.json"), approval.to_string()).unwrap();
}

fn enroll(dir: &Path, name: &str, channel: &str, abi: u32) -> PathBuf {
    let (home, job) = build(dir, name, channel, abi, &plan(name), Product::Ios);
    assert_eq!(pass(dir, &job).result["channel"], channel);
    home
}

fn build(
    dir: &Path,
    name: &str,
    channel: &str,
    abi: u32,
    embedded: &[u8],
    product: Product<'_>,
) -> (PathBuf, String) {
    let path = format!("apps/{name}");
    let home = dir.join(&path);
    let target = if matches!(product, Product::Android | Product::AndroidPictures) {
        "android-arm64"
    } else {
        "ios-arm64"
    };
    let readers = match product {
        Product::Pictures => vec![IOS_PICTURES],
        Product::AndroidPictures => vec![ANDROID_PICTURES],
        _ => vec![],
    };
    let config = json!({
        "domain":format!("org.example.{name}"), "channel":channel,
        "linked_capabilities":readers,
        "origin":format!("https://updates.example/{channel}/{name}.json"),
        "target":target, "runtime_abi":abi,
        "plan_format":exact_plan::FORMAT_VERSION, "schema_version":1
    });
    fs::write(dir.join("config.json"), config.to_string()).unwrap();
    fs::create_dir_all(dir.join("apps")).unwrap();
    pass(dir, &format!("keys config.json --out {path}"));
    fs::rename(home.join("root.pk8"), dir.join(format!("{name}.offline"))).unwrap();
    let boot = fs::read(home.join("delivery.json")).unwrap();
    let initial = home.join("initial");
    let mut manifest = manifest(&initial, embedded, abi, target);
    manifest
        .linked_capabilities
        .extend(readers.into_iter().map(String::from));
    let script = if let Product::Script(bytes, _) = product {
        add_script(&initial, &mut manifest, bytes);
        Some(bytes)
    } else {
        None
    };
    let sha = write_manifest(&initial, &manifest);
    let (bundle, selection) = if target == "ios-arm64" {
        let bundle = home.join("App.app");
        fs::create_dir(&bundle).unwrap();
        record(
            &bundle,
            Some(&boot),
            "hello.plan",
            embedded,
            script,
            None,
            None,
        )
        .unwrap();
        fs::write(bundle.join("hello.plan"), embedded).unwrap();
        let executable = format!("executable-{name}");
        let mut record = release_record(embedded, &boot, !matches!(product, Product::Fixed));
        record.compiled_sources = Some(vec![]);
        if let Product::Script(bytes, linked) = product {
            fs::write(bundle.join("app.ibc"), bytes).unwrap();
            record.reads_script = true;
            record.app_http = linked;
        }
        record.executable_sha256 = digest(executable.as_bytes());
        let record = serde_json::to_vec(&record).unwrap();
        let pin = digest(&record);
        fs::write(home.join("linked-expressions.json"), record).unwrap();
        fs::write(bundle.join("App"), executable).unwrap();
        ("App.app", format!("--ios-build {pin}:{path}/App.app/App"))
    } else {
        let bundle = home.join("assets");
        fs::create_dir(&bundle).unwrap();
        let mut app: Value = serde_json::from_slice(&boot).unwrap();
        app["linked_capabilities"] = json!(manifest.linked_capabilities);
        fs::write(bundle.join("delivery.json"), app.to_string()).unwrap();
        manifest.assets.remove("evolution.json");
        fs::write(
            bundle.join("delivery-assets.json"),
            serde_json::to_vec(&manifest.assets).unwrap(),
        )
        .unwrap();
        fs::write(bundle.join("app.plan"), embedded).unwrap();
        ("assets", String::new())
    };
    let job = format!(
        "sign {path}/initial/manifest.json --bootstrap {path}/{bundle}/delivery.json \
         --keys {path}/release --sha256 {sha} --commit initial --enroll {selection}"
    );
    (home, job)
}

fn keys(home: &Path) -> PathBuf {
    home.join("release")
}

fn sequence(home: &Path) -> String {
    fs::read_to_string(keys(home).join("sequence")).unwrap()
}

fn refused(dir: &Path, command: &str, reason: &str) {
    let out = run(dir, command);
    assert_ne!(out.exit_code, 0, "{command} unexpectedly succeeded");
    assert!(
        out.findings.iter().any(|f| f.message.contains(reason)),
        "{command}: {:?}",
        out.findings
    );
}

fn approval(dir: &Path) -> String {
    let checked = pass(dir, &format!("{PUSH} --check"));
    format!(
        "{PUSH} --expect {}",
        checked.result["comparison"].as_str().unwrap()
    )
}

fn activate(home: &Path, current: &Path, name: &str, other: &str, text: &str) {
    assert_eq!(adopt(home, current, name, other), plan(text));
}

fn adopt(home: &Path, current: &Path, name: &str, other: &str) -> Vec<u8> {
    let boot = fs::read(home.join("App.app/delivery.json")).unwrap();
    let assets = fs::read(home.join("App.app/delivery-assets.json")).unwrap();
    let launch = || {
        HostSession::launch_bootstrap_assets_json(
            &boot,
            home.join("store"),
            home.join("App.app"),
            &assets,
            PriorTermination::Unknown,
        )
        .unwrap()
    };
    let mut host = launch();
    let head = |route| fs::read(current.join(format!("{route}.json"))).unwrap();
    assert!(host.stage_metadata_json(&head(other), now()).is_err());
    let (id, blobs) = host.stage_metadata_json(&head(name), now()).unwrap();
    for blob in blobs {
        let input = fs::File::open(current.join("blobs").join(encode_hex(blob.sha256))).unwrap();
        host.stage_blob_reader(id, blob.sha256, input).unwrap();
    }
    host.activate(id, || Some(now())).unwrap();
    drop(host);
    launch().open_asset("hello.plan").unwrap()
}

#[test]
fn the_shared_plan_keeps_each_binarys_settings_identity() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    for (route, id) in [
        ("north", "org.example.north"),
        ("south", "org.example.south.shop"),
    ] {
        let (_, job) = build(
            dir,
            route,
            "production",
            1,
            &named_plan(id, route),
            Product::Ios,
        );
        pass(dir, &job);
    }
    let template = named_plan("org.example.template", "Checkout");
    let ios = dir.join(CHANNEL).join("ios-arm64");
    let mut payload = manifest(&ios, &template, 1, "ios-arm64");
    use exact_loader::exls;
    let launches = exls::encode(&exls::ExlsManifest {
        flags: 0,
        plan_sha256_prefix: exls::sha256_prefix_8(&template),
        pre_url_rows: Vec::new(),
    })
    .unwrap();
    fs::write(ios.join("blobs").join(digest(&launches)), &launches).unwrap();
    payload.assets.insert("launch.exls".into(), blob(&launches));
    approve(dir, "checkout", &[payload]);
    let pin = approval(dir);
    pass(dir, &pin);
    let current = dir.join(ORIGIN).join("current");
    for (route, other, id) in [
        ("north", "south", "org.example.north"),
        ("south", "north", "org.example.south.shop"),
    ] {
        let active = adopt(&dir.join("apps").join(route), &current, route, other);
        assert_eq!(exact_plan::Plan::decode(&active).unwrap().app_id, id);
        assert_eq!(active, named_plan(id, "Checkout"));
        let metadata: super::SignedUpdateMetadata =
            serde_json::from_slice(&fs::read(current.join(format!("{route}.json"))).unwrap())
                .unwrap();
        let manifest: BundleManifest = serde_json::from_str(&metadata.manifest).unwrap();
        let launch = fs::read(
            current
                .join("blobs")
                .join(encode_hex(manifest.assets["launch.exls"].sha256)),
        )
        .unwrap();
        exls::decode(&launch, Some(&active), false).unwrap();
        assert!(exls::decode(&launch, Some(&template), false).is_err());
    }
    assert!(!current.join("blobs").join(digest(&template)).exists());
    assert_eq!(fs::read_dir(current.join("blobs")).unwrap().count(), 6);
    assert_eq!(pass(dir, &pin).result["state"], "unchanged");
}

#[test]
fn one_channel_updates_distinct_apps_and_discovers_the_next_build() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let north = enroll(dir, "north", "production", 1);
    let south = enroll(dir, "south", "production", 1);
    let old = enroll(dir, "old", "production", 2);
    let preview = enroll(dir, "preview", "preview", 1);
    candidate(dir, "first");
    let checked = pass(dir, &format!("{PUSH} --check"));
    assert_eq!(checked.result["state"], "checked");
    assert_eq!(sequence(&north), "1");
    assert!(!dir.join(ORIGIN).exists());

    let first = pass(dir, PUSH);
    assert_eq!(first.result["comparison"], checked.result["comparison"]);
    assert_eq!(first.result["state"], "published");
    assert_eq!(first.result["enrolled"], 3);
    assert_eq!(first.result["compatible"], 2);
    assert_eq!(first.result["requires_binary"], 1);
    assert_eq!(first.result["blocked"][0]["domain"], "org.example.old");
    assert!(first.result["blocked"][0]["reason"]
        .as_str()
        .unwrap()
        .contains("ABI"));
    assert_eq!(first.result["plan_decoding"], "pending");
    let current = dir.join(ORIGIN).join("current");
    assert!(!current.join("old.json").exists());
    assert!(!current.join("preview.json").exists());
    assert_eq!(sequence(&old), "1");
    assert_eq!(sequence(&preview), "1");
    assert_eq!(fs::read_dir(current.join("blobs")).unwrap().count(), 3);
    activate(&north, &current, "north", "south", "first");
    activate(&south, &current, "south", "north", "first");
    let link = fs::read_link(&current).unwrap();
    assert_eq!(pass(dir, PUSH).result["state"], "unchanged");
    assert_eq!(fs::read_link(&current).unwrap(), link);
    assert_eq!(sequence(&north), "2");

    let west = enroll(dir, "west", "production", 1);
    let joined = pass(dir, PUSH);
    assert_eq!(joined.result["enrolled"], 4);
    assert_eq!(joined.result["changed"], 1);
    assert_eq!(sequence(&north), "2");
    activate(&west, &current, "west", "north", "first");
    candidate(dir, "second");
    assert_eq!(pass(dir, PUSH).result["changed"], 3);
    assert_eq!(sequence(&west), "3");
    assert_eq!(fs::read_dir(current.join("blobs")).unwrap().count(), 4);
}

#[test]
fn enrollment_requires_the_archived_build_and_its_embedded_assets() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let (home, job) = build(dir, "north", "production", 1, &plan("north"), Product::Ios);
    refused(
        dir,
        job.split(" --ios-build").next().unwrap(),
        "--ios-build",
    );
    let archive = home.join("App.app");
    fs::write(archive.join("App"), "different build").unwrap();
    refused(dir, &job, "Executable digest");
    fs::write(archive.join("App"), "executable-north").unwrap();
    let assets = archive.join("delivery-assets.json");
    let original = fs::read(&assets).unwrap();
    fs::write(&assets, "{}").unwrap();
    refused(dir, &job, "delivery-assets.json");
    assert_eq!(sequence(&home), "0");
    assert!(!keys(&home).join("enrollment.json").exists());
    fs::write(&assets, original).unwrap();
    pass(dir, &job);
    refused(dir, &job, "already enrolled");
    assert_eq!(sequence(&home), "1");
}

#[test]
fn a_channel_compares_each_ios_link_record_and_keeps_the_last_compatible_head() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let condition = |test: &str| {
        contract::compile(&format!(
            "component App:\n  state count = 1\n  view:\n    text ({test} ? \"Today\" : \"Away\")\n"
        ))
        .unwrap()
        .encode()
    };
    let embedded = condition("count == 1");
    for (name, product) in [("dynamic", Product::Ios), ("fixed", Product::Fixed)] {
        let (_, job) = build(dir, name, "production", 1, &embedded, product);
        pass(dir, &job);
    }
    let ios = dir.join(CHANNEL).join("ios-arm64");
    approve(dir, "one", &[manifest(&ios, &embedded, 1, "ios-arm64")]);
    assert_eq!(pass(dir, PUSH).result["changed"], 2);
    let current = dir.join(ORIGIN).join("current");
    let before = fs::read(current.join("fixed.json")).unwrap();
    let next = condition("count > 0 && count < 3");
    approve(dir, "two", &[manifest(&ios, &next, 1, "ios-arm64")]);
    let result = pass(dir, PUSH).result;
    assert_eq!(result["changed"], 1);
    assert_eq!(result["blocked"][0]["route"], "fixed");
    assert!(result["blocked"][0]["reason"]
        .as_str()
        .unwrap()
        .contains("body-unlinked"));
    assert_eq!(fs::read(current.join("fixed.json")).unwrap(), before);
    assert_eq!(sequence(&dir.join("apps/fixed")), "2");
    assert_eq!(sequence(&dir.join("apps/dynamic")), "3");

    let mut needs = manifest(&ios, &next, 1, "ios-arm64");
    needs.grants.insert("camera".into());
    approve(dir, "three", &[needs]);
    let link = fs::read_link(&current).unwrap();
    let held = pass(dir, PUSH).result;
    assert_eq!(held["requires_binary"], 2);
    assert_eq!(held["compatible"], 0);
    assert_eq!(held["changed"], 0);
    assert_eq!(fs::read_link(&current).unwrap(), link);
}

#[test]
fn a_script_update_holds_only_builds_without_the_needed_native_links() {
    use super::ios_updates::{http_module, module, titled};
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let embedded = titled("label");
    let plain = module(&["label"]);
    let http = http_module();
    let ios = dir.join(CHANNEL).join("ios-arm64");
    let release = |commit: &str, script: &[u8]| {
        let mut payload = manifest(&ios, &embedded, 1, "ios-arm64");
        add_script(&ios, &mut payload, script);
        approve(dir, commit, &[payload]);
    };
    let join = |name, script: &[u8], linked| {
        let (_, job) = build(
            dir,
            name,
            "production",
            1,
            &embedded,
            Product::Script(script, linked),
        );
        pass(dir, &job);
    };
    join("local", &plain, Some(false));
    join("network", &http, Some(true));
    release("online", &http);
    let result = pass(dir, PUSH).result;
    assert_eq!(result["changed"], 1);
    assert_eq!(result["blocked"][0]["route"], "local");
    let reason = result["blocked"][0]["reason"].as_str().unwrap();
    assert!(reason.starts_with("app.ibc needs exact:http"), "{reason}");
    assert_eq!(sequence(&dir.join("apps/local")), "1");
    assert_eq!(sequence(&dir.join("apps/network")), "2");
    // The new field also needs a control that neither build has.
    let field = contract::compile(
        "component App:\n  state words = \"\"\n  action edit(value: string):\n    words = value\n  \
         view:\n    input value=words input=edit aria-label=\"Words\"\n",
    );
    let payload = manifest(&ios, &field.unwrap().encode(), 1, "ios-arm64");
    approve(dir, "forgotten", &[payload]);
    refused(dir, PUSH, "include it in the update");
    release("offline", &plain);
    assert_eq!(pass(dir, PUSH).result["changed"], 2);
    let older = enroll(dir, "older", "production", 1);
    let checked = pass(dir, &format!("{PUSH} --check")).result;
    assert_eq!(checked["compatible"], 2);
    assert_eq!(checked["blocked"][0]["route"], "older");
    let why = checked["blocked"][0]["reason"].as_str().unwrap();
    assert!(why.contains("plan.kind-unlinked"), "{why}");
    assert_eq!(sequence(&older), "1");
    join("legacy", &plain, None);
    release("online", &http);
    refused(dir, PUSH, "cannot confirm");
    assert_eq!(sequence(&dir.join("apps/network")), "3");
}

#[test]
fn a_build_waits_for_a_reader_that_only_a_new_binary_brings() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let page = |cart: &str| {
        contract::compile(&format!(
            "type Cart = {{ id: string{cart} }}\n\ncomponent App:\n  state cart = Cart(id=\"a\")\n  \
             view:\n    column:\n      image \"assets/banner.png\" alt=\"\"\n      text cart.id\n"
        ))
        .unwrap()
        .encode()
    };
    let (plain, rated) = (page(""), page(", stars: number = 0"));
    for (name, embedded, product) in [
        ("older", &plain, Product::Ios),
        ("newer", &rated, Product::Pictures),
    ] {
        let (_, job) = build(dir, name, "production", 1, embedded, product);
        pass(dir, &job);
    }
    let ios = dir.join(CHANNEL).join("ios-arm64");
    let release = |commit: &str, plan: &[u8], assets: &[(&str, &[u8])]| {
        let mut payload = manifest(&ios, plan, 1, "ios-arm64");
        payload.linked_capabilities.insert(IOS_PICTURES.into());
        for (name, data) in assets {
            fs::write(ios.join("blobs").join(digest(data)), data).unwrap();
            payload.assets.insert((*name).into(), blob(data));
        }
        approve(dir, commit, &[payload]);
    };
    let older_waits = |reason: &str| {
        let result = pass(dir, PUSH).result;
        assert_eq!(result["changed"], 1, "{reason}");
        assert_eq!(result["requires_binary"], 1, "{reason}");
        assert_eq!(result["blocked"][0]["route"], "older");
        let why = result["blocked"][0]["reason"].as_str().unwrap();
        assert!(why.contains(reason), "{why}");
    };
    release(
        "picture",
        &plain,
        &[("assets/banner.png", b"\x89PNG\r\n\x1a\n")],
    );
    older_waits(IOS_PICTURES);
    release("default", &rated, &[]);
    older_waits("table.field_defaults");
    release("words", &plain, &[]);
    assert_eq!(pass(dir, PUSH).result["changed"], 2);
    let collections = |plan: &[u8]| {
        let mut payload = manifest(&ios, plan, 1, "ios-arm64");
        payload.assets.remove("hello.plan").unwrap();
        payload.assets.insert("origin.plan".into(), blob(plan));
        approve(dir, "collections", &[payload]);
    };
    collections(b"not a plan");
    refused(dir, PUSH, "cannot read origin.plan");
    collections(&plain);
    let result = pass(dir, PUSH).result;
    assert_eq!(result["requires_binary"], 2);
    let why = result["blocked"][0]["reason"].as_str().unwrap();
    assert!(why.contains("does not open origin.plan"), "{why}");
}

#[test]
fn an_apk_without_the_picture_reader_waits_and_a_missing_name_stops_all() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    for (name, product) in [
        ("older", Product::Android),
        ("newer", Product::AndroidPictures),
    ] {
        let (_, job) = build(dir, name, "production", 1, &plan(name), product);
        pass(dir, &job);
    }
    let path = dir.join(CHANNEL).join("android-arm64");
    let mut payload = manifest(&path, &plan("next"), 1, "android-arm64");
    payload.linked_capabilities.extend([
        ANDROID_PICTURES.into(),
        format!("{ANDROID_APK_PICTURES}maps"),
    ]);
    approve(dir, "words", &[payload.clone()]);
    assert_eq!(pass(dir, PUSH).result["changed"], 2);
    let (name, data) = ("assets/mark.png", b"blue");
    fs::write(path.join("blobs").join(digest(data)), data).unwrap();
    payload.assets.insert(name.into(), blob(data));
    approve(dir, "unnamed", &[payload.clone()]);
    refused(dir, PUSH, "picture assets/mark.png requires");
    let binding = format!("{ANDROID_HOST}.file:{name}#{}", &digest(data)[..16]);
    payload.linked_capabilities.insert(binding);
    approve(dir, "picture", &[payload]);
    let result = pass(dir, PUSH).result;
    assert_eq!(result["changed"], 1);
    assert_eq!(result["blocked"][0]["route"], "older");
    let why = result["blocked"][0]["reason"].as_str().unwrap();
    assert!(
        why.contains(name) && why.contains(ANDROID_PICTURES),
        "{why}"
    );
}

/// Sign the head of `name` again so that it expires at once, as if the channel had been idle.
fn expire(dir: &Path, name: &str) {
    use exact_trust::{parse_targets, parse_timestamp, serialize_targets, serialize_timestamp};
    let origin = dir.join(ORIGIN);
    let current = origin.join("current");
    let bytes = fs::read(current.join(format!("{name}.json"))).unwrap();
    let mut head: SignedUpdateMetadata = serde_json::from_slice(&bytes).unwrap();
    let sign = |role: &str, text: &str| {
        let key = dir.join(format!("apps/{name}/release/{role}.pk8"));
        let key = ring::signature::Ed25519KeyPair::from_pkcs8(&fs::read(key).unwrap()).unwrap();
        super::common::sign_with(&key, text)
    };
    let mut targets = parse_targets(head.targets.as_bytes()).unwrap().1;
    let expired = targets.issued_at + 1;
    targets.expires_at = expired;
    let signed = sign("targets", &serialize_targets(&targets));
    let old = head.timestamp.unwrap();
    let mut timestamp = parse_timestamp(old.as_bytes()).unwrap().1;
    timestamp.expires_at = expired;
    timestamp.targets_sha256 = blob(&signed).sha256;
    let fresh = sign("timestamp", &serialize_timestamp(&timestamp));
    head.timestamp = Some(String::from_utf8(fresh).unwrap());
    head.targets = String::from_utf8(signed).unwrap();
    let aged = serde_json::to_vec(&head).unwrap();
    fs::write(origin.join("archive").join(digest(&aged)), &aged).unwrap();

    let link = fs::read_link(&current).unwrap();
    let generation = origin.join(link.parent().unwrap());
    let index = fs::read_to_string(generation.join("index.json")).unwrap();
    let index = index.replace(&digest(&bytes), &digest(&aged));
    fs::write(generation.join("index.json"), &index).unwrap();
    let serving = link.with_file_name(digest(index.as_bytes()));
    fs::rename(origin.join(&link), origin.join(&serving)).unwrap();
    let served = origin.join(&serving).join(format!("{name}.json"));
    fs::remove_file(&served).unwrap();
    fs::write(served, aged).unwrap();
    fs::remove_file(&current).unwrap();
    std::os::unix::fs::symlink(serving, current).unwrap();
    while now() <= expired {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn another_push_replaces_an_expired_head_and_keeps_the_fresh_ones() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let north = enroll(dir, "north", "production", 1);
    let south = enroll(dir, "south", "production", 1);
    candidate(dir, "first");
    assert_eq!(pass(dir, PUSH).result["changed"], 2);
    expire(dir, "north");
    assert_eq!(pass(dir, PUSH).result["changed"], 1);
    assert_eq!(sequence(&north), "3");
    assert_eq!(sequence(&south), "2");
    let current = dir.join(ORIGIN).join("current");
    activate(&north, &current, "north", "south", "first");
    assert_eq!(pass(dir, PUSH).result["state"], "unchanged");
}

#[test]
fn target_manifests_do_not_cross_platforms_or_silently_drop_one() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    enroll(dir, "north", "production", 1);
    let android_id = "org.example.south";
    let (android, job) = build(
        dir,
        "south",
        "production",
        1,
        &named_plan(android_id, "south"),
        Product::Android,
    );
    pass(dir, &job);
    candidate(dir, "first");
    refused(dir, PUSH, "android-arm64");
    assert!(!dir.join(ORIGIN).exists());
    let targets = ["ios-arm64", "android-arm64"];
    let manifests =
        targets.map(|target| manifest(&dir.join(CHANNEL).join(target), &plan(target), 1, target));
    approve(dir, "both", &manifests);
    assert_eq!(pass(dir, PUSH).result["compatible"], 2);
    for (name, target) in [("north", "ios-arm64"), ("south", "android-arm64")] {
        let head: Value = serde_json::from_slice(
            &fs::read(dir.join(ORIGIN).join(format!("current/{name}.json"))).unwrap(),
        )
        .unwrap();
        let body: BundleManifest =
            serde_json::from_str(head["manifest"].as_str().unwrap()).unwrap();
        assert_eq!(body.target, target);
        let asset = exact_delivery::plan_asset_names(&body).next().unwrap();
        if target == "android-arm64" {
            assert_eq!(body.assets[asset], blob(&named_plan(android_id, target)));
            assert!(FEATURE_HOSTS[1]
                .plan_files(&body.assets)
                .is_subset(&body.linked_capabilities));
        } else {
            assert_eq!(body.assets[asset], blob(&plan(target)));
        }
    }
    assert_eq!(sequence(&android), "2");
}

#[test]
fn approval_covers_enrollment_payload_and_every_predecessor() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let north = enroll(dir, "north", "production", 1);
    candidate(dir, "first");
    let single = approval(dir);
    let south = enroll(dir, "south", "production", 1);
    refused(dir, &single, "receipt differs");
    let both = approval(dir);
    candidate(dir, "second");
    refused(dir, &both, "receipt differs");
    assert_eq!(sequence(&north), "1");
    assert!(!dir.join(ORIGIN).exists());
    let next = approval(dir);
    pass(dir, &next);
    assert_eq!(pass(dir, &next).result["state"], "unchanged");
    let current = dir.join(ORIGIN).join("current");
    let link = fs::read_link(&current).unwrap();
    let old = fs::read(current.join("north.json")).unwrap();
    let missing = dir.join("missing");
    fs::rename(&south, &missing).unwrap();
    refused(dir, PUSH, "missing enrollment");
    fs::rename(&missing, &south).unwrap();
    candidate(dir, "first");
    refused(dir, &both, "receipt differs");
    let revert = approval(dir);
    let sequence_file = keys(&south).join("sequence");
    fs::rename(&sequence_file, &missing).unwrap();
    refused(dir, &revert, "route south");
    assert_eq!(fs::read_link(&current).unwrap(), link);
    assert_eq!(fs::read(current.join("north.json")).unwrap(), old);
    fs::rename(&missing, &sequence_file).unwrap();
    assert_eq!(pass(dir, &revert).result["changed"], 2);
    assert_eq!(sequence(&north), "4");
    assert_eq!(sequence(&south), "3");
    let history = dir.join(ORIGIN).join("archive").join(digest(&old));
    fs::write(history, b"damaged").unwrap();
    candidate(dir, "third");
    refused(dir, PUSH, "published predecessor");
    assert_eq!(sequence(&north), "4");
}

#[test]
fn bad_evidence_is_not_a_binary_hold_and_never_partially_publishes() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let north = enroll(dir, "north", "production", 1);
    let old = enroll(dir, "old", "production", 2);
    candidate(dir, "first");
    let ios = dir.join(CHANNEL).join("ios-arm64");
    let replace = |path: PathBuf, reason: &str| {
        let saved = fs::read(&path).unwrap();
        fs::write(&path, b"damaged").unwrap();
        refused(dir, PUSH, reason);
        fs::write(&path, saved).unwrap();
        assert_eq!(sequence(&north), "1");
        assert!(!dir.join(ORIGIN).exists());
    };
    replace(old.join("App.app/delivery.json"), "differs from enrollment");
    replace(old.join("initial/update.json"), "differs from enrollment");
    replace(
        old.join("linked-expressions.json"),
        "Record digest mismatch",
    );
    replace(old.join("initial/blobs").join(digest(&plan("old"))), "blob");
    replace(north.join("App.app/App"), "Executable digest mismatch");
    replace(
        ios.join("manifest.json"),
        "differs from the approved digest",
    );
    replace(ios.join("blobs").join(digest(&plan("first"))), "blob");
    let mut broken = manifest(&ios, &plan("first"), 1, "ios-arm64");
    broken.schema.writes = 2;
    broken.schema.max_read = 2;
    approve(dir, "incompatible", &[broken]);
    refused(dir, PUSH, "read each other's writes");
    assert_eq!(sequence(&north), "1");
    assert!(!dir.join(ORIGIN).exists());
}

#[test]
fn channel_selection_does_not_reinterpret_other_push_modes_or_paths() {
    let scratch = Scratch::new(&[("x", b"{}")]);
    let dir = &scratch.0;
    let home = enroll(dir, "north", "production", 1);
    candidate(dir, "first");
    refused(dir, "push --channel ../production", "lowercase");
    refused(dir, "push --channel preview", "No apps enrolled");
    for other in [
        "ios",
        "macos",
        "--set x",
        "--out x",
        "--publish",
        "--stage",
        "--keys x",
        "--ios-build x",
        "--candidate x",
        "--profile app-store",
        "--fleet-sha256 x",
        "--expect x",
        "--check --expect x",
    ] {
        refused(dir, &format!("{PUSH} {other}"), "Use --channel");
    }
    std::os::unix::fs::symlink(home.join("release"), dir.join(ORIGIN)).unwrap();
    refused(dir, PUSH, "not a link");
    assert_eq!(sequence(&home), "1");
    assert!(!keys(&home).join("current").exists());
}

#[test]
fn a_renewal_needs_new_approval_and_reissues_only_the_affected_head() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let north = enroll(dir, "north", "production", 1);
    let south = enroll(dir, "south", "production", 1);
    candidate(dir, "first");
    let first = approval(dir);
    pass(dir, &first);
    let renew = "keys renew apps/north/delivery.json --keys apps/north --new-root-key";
    let first_roots = fs::read(north.join("release/roots.json")).unwrap();
    fs::rename(dir.join("north.offline"), north.join("root.pk8")).unwrap();
    pass(dir, renew);
    fs::copy(north.join("roots.json"), north.join("release/roots.json")).unwrap();
    refused(dir, &first, "receipt differs");
    let second = approval(dir);
    assert_eq!(pass(dir, &second).result["changed"], 1);
    assert_eq!(sequence(&north), "3");
    assert_eq!(sequence(&south), "2");
    let current = dir.join(ORIGIN).join("current");
    activate(&north, &current, "north", "south", "first");
    assert_eq!(pass(dir, &second).result["state"], "unchanged");
    fs::write(north.join("release/roots.json"), first_roots).unwrap();
    refused(dir, &format!("{PUSH} --check"), "root list");
    fs::copy(north.join("roots.json"), north.join("release/roots.json")).unwrap();
    fs::remove_file(current.join("south.json")).unwrap();
    refused(dir, PUSH, "south");
}

#[test]
fn a_channel_will_not_reset_history_or_serve_a_redirected_blob_pool() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let home = enroll(dir, "north", "production", 1);
    candidate(dir, "first");
    let origin = dir.join(ORIGIN);
    let first = pass(dir, PUSH);
    assert!(first.text.contains("1 app enrolled."));
    let current = origin.join("current");
    let link = fs::read_link(&current).unwrap();
    fs::remove_file(&current).unwrap();
    candidate(dir, "second");
    refused(dir, PUSH, "missing current");
    std::os::unix::fs::symlink(&link, &current).unwrap();
    let generation = origin.join(link.parent().unwrap());
    fs::rename(&generation, dir.join("elsewhere")).unwrap();
    std::os::unix::fs::symlink(dir.join("elsewhere"), &generation).unwrap();
    refused(dir, PUSH, "origin/release-");
    fs::remove_file(&generation).unwrap();
    fs::rename(dir.join("elsewhere"), &generation).unwrap();
    fs::rename(origin.join("blobs"), dir.join("pool")).unwrap();
    std::os::unix::fs::symlink(home.join("release"), origin.join("blobs")).unwrap();
    refused(dir, PUSH, "blobs");
    assert_eq!(sequence(&home), "2");
    assert_eq!(fs::read_link(&current).unwrap(), link);
}

#[test]
fn a_first_push_that_stopped_before_its_switch_can_run_again() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let home = enroll(dir, "north", "production", 1);
    enroll(dir, "south", "production", 1);
    candidate(dir, "first");
    pass(dir, PUSH);
    let origin = dir.join(ORIGIN);
    let current = origin.join("current");
    let link = fs::read_link(&current).unwrap();
    // The state after the objects moved into the origin and before the switch.
    let switch = origin.join(link.with_file_name("switch"));
    fs::rename(&current, switch).unwrap();
    assert_eq!(pass(dir, PUSH).result["state"], "published");
    activate(&home, &current, "north", "south", "first");
}

#[test]
fn a_release_needs_one_origin_and_one_stream_per_route() {
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let north = enroll(dir, "north", "production", 1);
    let south = enroll(dir, "south", "production", 1);
    candidate(dir, "first");
    let entry = keys(&south).join("enrollment.json");
    let mut member: Value = serde_json::from_slice(&fs::read(&entry).unwrap()).unwrap();
    member["channel"] = json!("preview");
    fs::write(&entry, member.to_string()).unwrap();
    refused(dir, PUSH, "differs from enrollment");
    member["channel"] = json!("production");
    for (other, prefix, reason) in [
        (&south, "other", "common origin"),
        (&north, "production", "already bound"),
    ] {
        let bootstrap = "App.app/delivery.json";
        let mut app: Value =
            serde_json::from_slice(&fs::read(other.join(bootstrap)).unwrap()).unwrap();
        app["origin"] = json!(format!("https://updates.example/{prefix}/south.json"));
        let bytes = serde_json::to_vec(&app).unwrap();
        fs::write(south.join(bootstrap), &bytes).unwrap();
        member["bootstrap_sha256"] = json!(digest(&bytes));
        fs::write(&entry, member.to_string()).unwrap();
        refused(dir, PUSH, reason);
    }
    assert_eq!(sequence(&north), "1");
    assert!(!dir.join(ORIGIN).exists());
}

#[test]
#[ignore = "explicit 10,000-app local channel measurement"]
fn ten_thousand_apps_share_a_channel() {
    use std::time::Instant;
    let scratch = Scratch::new(&[]);
    let dir = &scratch.0;
    let mut embedded = exact_plan::Plan::decode(&plan("initial")).unwrap();
    let start = Instant::now();
    for i in 0..10_000 {
        let name = format!("shop-{i}");
        embedded.app_id = format!("org.example.{name}");
        let abi = if i < 2 { 2 } else { 1 };
        let (_, job) = build(
            dir,
            &name,
            "production",
            abi,
            &embedded.encode(),
            Product::Ios,
        );
        let out = run(dir, &job);
        assert_eq!(out.verdict, Verdict::Pass, "{:?}", out.findings);
    }
    candidate(dir, "shared");
    let ready = start.elapsed();
    let published = pass(dir, PUSH);
    let switched = start.elapsed();
    eprintln!("{}", published.text);
    assert_eq!(published.result["enrolled"], 10_000);
    assert_eq!(published.result["changed"], 9_998);
    assert_eq!(published.result["requires_binary"], 2);
    let current = dir.join(ORIGIN).join("current");
    assert_eq!(fs::read_dir(&current).unwrap().count(), 9_999);
    assert_eq!(fs::read_dir(current.join("blobs")).unwrap().count(), 10_000);
    let mut updated = exact_plan::Plan::decode(&plan("shared")).unwrap();
    let mut manifest: BundleManifest = serde_json::from_slice(
        &fs::read(dir.join(CHANNEL).join("ios-arm64/manifest.json")).unwrap(),
    )
    .unwrap();
    for i in 0..10_000 {
        let name = format!("shop-{i}");
        let head = current.join(format!("{name}.json"));
        if i < 2 {
            assert!(!head.exists());
            continue;
        }
        let signed: super::SignedUpdateMetadata =
            serde_json::from_slice(&fs::read(head).unwrap()).unwrap();
        let (_, targets) = exact_trust::parse_targets(signed.targets.as_bytes()).unwrap();
        assert_eq!(targets.domain, format!("org.example.{name}"));
        assert_eq!(targets.channel, "production");
        assert_eq!(targets.sequence, 2);
        updated.app_id = targets.domain;
        let expected = updated.encode();
        manifest.assets.insert("hello.plan".into(), blob(&expected));
        assert_eq!(signed.manifest, serde_json::to_string(&manifest).unwrap());
        let served = fs::read(current.join("blobs").join(digest(&expected))).unwrap();
        assert_eq!(served, expected);
    }
    eprintln!(
        "enroll {ready:?}, push {:?}, read back {:?}",
        switched - ready,
        start.elapsed() - switched
    );
}
