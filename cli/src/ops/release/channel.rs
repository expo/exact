use super::{expressions::Build, push::PLAN_NEEDS, *};
use crate::ops::signing::{self, signer};
use exact_delivery::prepare::{
    channel::{check_embedded, valid_name, Channel, Enrollment, PlanFiles},
    input,
};
use exact_delivery::DeliveryBootstrap;
use exact_loader::exls;
use exact_plan::{collection::CollectionPlan, Plan};
use exact_trust::sha256_hex;
use std::collections::BTreeMap;
use std::fs;
use std::path::Component;

fn collection_bytes(collection: &CollectionPlan, plan: Plan) -> Result<Vec<u8>, String> {
    let declaration = collection.declaration().clone();
    match (collection.account_partition(), collection.paging()) {
        (Some(account), _) => CollectionPlan::from_plan_account(plan, declaration, &account),
        (None, Some(paging)) => CollectionPlan::from_plan_paged(plan, declaration, paging),
        (None, None) => CollectionPlan::from_plan(plan, declaration),
    }
    .map(|(_, bytes)| bytes)
    .map_err(|e| e.to_string())
}

fn bind_plan(name: &'static str, files: &PlanFiles, embedded: &[u8]) -> Result<PlanFiles, String> {
    let decode = |bytes: &[u8]| {
        if name == "origin.plan" {
            push::collection(bytes).map(CollectionPlan::into_plan)
        } else {
            Plan::decode(bytes).map_err(|e| format!("Cannot read {name}: {e}"))
        }
    };
    let id = decode(embedded)?.app_id;
    let mut plan = decode(&files[name])?;
    let mut bound = PlanFiles::new();
    let collection = if name == "origin.plan" {
        name
    } else {
        "app.collection"
    };
    let envelope = files
        .get(collection)
        .map(|bytes| push::collection(bytes))
        .transpose()?;
    if let Some(app) = &envelope {
        if app.plan().encode() != plan.encode()
            || collection_bytes(app, plan.clone())? != files[collection]
        {
            return Err(format!("Use {collection} from the same build as {name}."));
        }
    }
    let launches = files
        .get("launch.exls")
        .map(|bytes| exls::decode(bytes, Some(&files[name]), false))
        .transpose()?;
    if plan.app_id == id {
        return Ok(bound);
    }
    if name != "origin.plan" && plan.encode() != files[name] {
        return Err(format!(
            "Cannot preserve the exact contents of {name}. Rebuild it with this toolchain."
        ));
    }
    plan.app_id = id;
    if name != "origin.plan" {
        bound.insert(name, plan.encode());
    }
    if let Some(app) = envelope {
        bound.insert(collection, collection_bytes(&app, plan)?);
    }
    if let Some(mut launches) = launches {
        launches.plan_sha256_prefix = exls::sha256_prefix_8(&bound[name]);
        bound.insert("launch.exls", exls::encode(&launches)?);
    }
    Ok(bound)
}

fn directory(path: &Path) -> signer::Result<()> {
    if !path.symlink_metadata()?.is_dir() {
        return Err(format!("Expected a directory, not a link: {}", path.display()).into());
    }
    Ok(())
}

fn archived(home: &Path, path: &Path) -> signer::Result<PathBuf> {
    let relative = path.strip_prefix(home).unwrap_or(path);
    if !relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err("Keep the archived build and recovery inside the app folder.".into());
    }
    let full = home.join(relative);
    if full.canonicalize()? != home.canonicalize()?.join(relative) {
        return Err("Use archived files, not symbolic links.".into());
    }
    Ok(relative.into())
}

fn load(home: &Path, selected: &str, bootstrap: &str) -> signer::Result<(String, Build)> {
    let (pin, path) = selected
        .split_once(':')
        .ok_or("Use RECORD_SHA256:EXECUTABLE.")?;
    let path = archived(home, Path::new(path))?;
    let selected = format!("{pin}:{}", path.display());
    let build = Build::load(home, &selected)?;
    build.check_bootstrap(bootstrap)?;
    Ok((selected, build))
}

pub(in crate::ops) fn enroll(
    request: &Request,
    keys: &Path,
    bootstrap: &Path,
    manifest: &Path,
) -> signer::Result<Enrollment> {
    let home = keys
        .parent()
        .filter(|_| keys.ends_with("release"))
        .ok_or("Use apps/<route>/release for the signing keys.")?;
    directory(home)?;
    directory(keys)?;
    let route = home
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| valid_name(n))
        .ok_or("Use a route of 1 to 96 lowercase letters, digits or hyphens.")?;
    if home != request.cwd.join("apps").join(route) {
        return Err("Use apps/<route>/release in the signing workspace.".into());
    }
    directory(&request.cwd.join("apps"))?;
    if keys.join("enrollment.json").try_exists()? {
        return Err(
            format!("Route {route} is already enrolled. Use a new route for a new build.").into(),
        );
    }
    let bytes = input(bootstrap)?;
    let (app, _) = DeliveryBootstrap::parse_for_launch(&bytes)?;
    if !valid_name(&app.channel) || !app.origin.ends_with(&format!("/{route}.json")) {
        return Err(format!("Use a channel of lowercase letters, digits or hyphens and an origin ending in /{route}.json.").into());
    }
    let bootstrap_sha256 = sha256_hex(&bytes);
    let ios_build = match (app.target.as_str(), request.string("ios-build")) {
        ("ios-arm64", Some(selection)) => {
            let (pin, path) = selection
                .split_once(':')
                .ok_or("Use RECORD_SHA256:EXECUTABLE.")?;
            let file = request.cwd.join(path);
            if file.with_file_name("delivery.json") != bootstrap {
                return Err("Use delivery.json inside the selected iOS app.".into());
            }
            Some(
                load(
                    home,
                    &format!("{pin}:{}", file.display()),
                    &bootstrap_sha256,
                )?
                .0,
            )
        }
        ("ios-arm64", None) => {
            return Err("Enroll an iOS app with --ios-build RECORD_SHA256:EXECUTABLE.".into())
        }
        ("android-arm64", None) => None,
        _ => return Err("Enroll an iOS or Android release. Only iOS takes --ios-build.".into()),
    };
    let recovery = archived(home, manifest)?.with_file_name("update.json");
    let relative = archived(home, bootstrap)?;
    check_embedded(&app, bootstrap, manifest, request.string("sha256").unwrap())?;
    Ok(Enrollment {
        channel: app.channel,
        bootstrap: relative,
        bootstrap_sha256,
        recovery,
        recovery_sha256: String::new(),
        ios_build,
    })
}

fn enrollments(apps: &Path, channel: &str) -> signer::Result<BTreeMap<String, Enrollment>> {
    directory(apps).map_err(|e| format!("Read apps/ in the signing workspace: {e}. Run here after signing the embedded release with --enroll."))?;
    let mut members = BTreeMap::new();
    for entry in fs::read_dir(apps)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "Invalid app directory.")?;
        if !valid_name(&name) || !entry.file_type()?.is_dir() {
            return Err(format!("Expected a route directory under apps/, found {name}.").into());
        }
        let home = entry.path();
        let keys = home.join("release");
        directory(&keys)?;
        let bytes = input(&keys.join("enrollment.json"))
            .map_err(|e| format!("Route {name}: {e}. Sign the embedded release with --enroll."))?;
        let mut member: Enrollment = serde_json::from_slice(&bytes)?;
        member.bootstrap = home.join(archived(&home, &member.bootstrap)?);
        if member.channel != channel {
            let bytes = input(&member.bootstrap)?;
            let app: DeliveryBootstrap = serde_json::from_slice(&bytes)?;
            if app.channel != member.channel || sha256_hex(&bytes) != member.bootstrap_sha256 {
                return Err(
                    format!("Route {name}: channel or bootstrap differs from enrollment.").into(),
                );
            }
            continue;
        }
        member.recovery = home.join(archived(&home, &member.recovery)?);
        members.insert(name, member);
    }
    if members.is_empty() {
        return Err(format!(
            "No apps enrolled in {channel}. Sign the embedded release with --enroll."
        )
        .into());
    }
    Ok(members)
}

fn count(value: usize) -> String {
    let mut digits = value.to_string();
    let mut at = digits.len();
    while at > 3 {
        at -= 3;
        digits.insert(at, ',');
    }
    digits
}

fn run(request: &Request, name: &str) -> signer::Result<Outcome> {
    let check = request.flag("check");
    let expect = request.string("expect");
    if request.host.is_some()
        || request.flag("stage")
        || request.flag("publish")
        || request
            .args
            .iter()
            .any(|(&key, value)| !matches!(key, "channel" | "expect") && value.is_some())
        || expect.is_some_and(|pin| check || exact_delivery::decode_hex(pin).is_none())
    {
        return Err("Use --channel NAME alone, with --check, or with --expect DIGEST.".into());
    }
    if !valid_name(name) {
        return Err("Use a channel of 1 to 96 lowercase letters, digits or hyphens.".into());
    }
    let apps = request.cwd.join("apps");
    let members = enrollments(&apps, name)?;
    let channels = request.cwd.join("channels");
    let dir = channels.join(name);
    directory(&channels)?;
    directory(&dir)?;
    let origin = dir.join("origin");
    if origin.try_exists()? {
        directory(&origin)?;
    }
    let channel = Channel {
        name,
        directory: &dir,
        apps: &members,
        needs: PLAN_NEEDS,
        bind: bind_plan,
        check,
        expect,
    };
    let mut findings = Vec::new();
    let invalid = |e: Box<dyn std::error::Error>| {
        exact_delivery::Error::Io(std::io::Error::other(e.to_string()))
    };
    let result = channel.release(
        |route, app| {
            app.ios_build
                .as_ref()
                .map(|selection| {
                    let (_, build) = load(&apps.join(route), selection, &app.bootstrap_sha256)
                        .map_err(invalid)?;
                    Ok(build)
                })
                .transpose()
        },
        |route, app, held, now| {
            let keys = apps.join(route).join("release");
            let roots = signer::roots::Roots::of(&keys, app).map_err(invalid)?;
            signer::roots::check_current(&roots, now).map_err(invalid)?;
            roots.list().check_reaches(&app.root_text)?;
            roots.list().check_reaches(held)?;
            Ok(roots.list().newest().0.clone())
        },
        |job| {
            let keys = apps.join(job.route).join("release");
            let signed = signer::sign_manifest(
                &keys,
                job.bootstrap,
                job.manifest,
                None,
                job.commit,
                job.now,
                Some(job.before),
            )
            .map_err(invalid)?;
            if let Some(warning) = signing::range_warning(&signed) {
                findings.push(warning.actual(job.route));
            }
            Ok(signed.update)
        },
    )?;
    findings.extend(signing::root_warning(request, &result.roots, true));
    let enrolled = members.len();
    let held = result.blocked.len();
    let compatible = enrolled - held;
    let changed = result.changed;
    let (state, action) = if check {
        (
            "checked",
            format!(
                "{} would change. Comparison {}",
                count(changed),
                result.comparison
            ),
        )
    } else if changed == 0 {
        ("unchanged", "No change.".to_owned())
    } else {
        (
            "published",
            format!(
                "Published {} to channels/{name}/origin/current/",
                count(changed)
            ),
        )
    };
    let verb = if held == 1 { "requires" } else { "require" };
    let noun = if enrolled == 1 { "app" } else { "apps" };
    let mut text = format!(
        "{name}: {} {noun} enrolled. {} compatible. {} {verb} a new binary.\n{action}",
        count(enrolled),
        count(compatible),
        count(held)
    );
    for app in result.blocked.iter().take(5) {
        text.push_str(&format!(
            "\n{} ({}): {}",
            app.domain, app.target, app.reason
        ));
    }
    if held > 5 {
        text.push_str("\nUse --json for all blocked apps.");
    }
    let mut receipt = json!({
        "channel":name, "state":state, "enrolled":enrolled, "compatible":compatible,
        "requires_binary":held, "blocked":result.blocked, "changed":changed,
        "comparison":result.comparison, "bootstrap_provenance":"unverified",
        "plan_decoding":"pending", "saved_states":if compatible != 0 {"checked"} else {"not checked"}
    });
    if result.ios_checked {
        for (key, status) in [
            ("ios_expressions", "checked"),
            ("ios_kinds", "checked"),
            ("ios_styles", "partial"),
        ] {
            receipt[key] = json!({"status":status, "scope":"compatible iOS builds"});
        }
        text.push_str("\niOS style coverage partial.");
    }
    text.push_str("\nBinary provenance unverified. Plan decoding pending.");
    Ok(Outcome {
        result: receipt,
        text,
        findings,
        ..Outcome::default()
    })
}

pub(super) fn push(request: &Request, name: &str) -> Outcome {
    run(request, name).unwrap_or_else(|e| {
        Outcome::refused(vec![Diagnostic::new(
            ids::PUSH_UPDATE_REFUSED,
            format!("Local channel: {e}"),
        )
        .lost("Publication could not be confirmed. Retry the same revision after an interruption.")
        .fix(crate::ops::help::step(
            "push",
            "Inspect the channel options",
        ))])
    })
}

#[test]
fn binding_a_collection_keeps_its_partition_and_matches_the_android_plan() {
    for (fixture, target) in [
        ("contract/tests/fixtures/account", "ios"),
        ("apps/notes/fixtures/local", "android"),
    ] {
        let file = exact_apple_tool::root().join(fixture).join("app.contract");
        let contract::PortCompiled::Collection(app) =
            contract::compile_path_ported_for_target(&file, target).unwrap()
        else {
            panic!("expected a collection")
        };
        let mut installed = app.plan.plan().clone();
        installed.app_id = "org.example.store".into();
        let original = app.plan.plan().encode();
        let embedded = installed.encode();
        let envelope = collection_bytes(&app.plan, installed).unwrap();
        let ios = PlanFiles::from([("origin.plan", app.envelope.clone())]);
        let bound = bind_plan("origin.plan", &ios, &envelope).unwrap();
        assert_eq!(bound["origin.plan"], envelope);
        let read = push::collection(&bound["origin.plan"]).unwrap();
        assert_eq!(read.account_partition(), app.plan.account_partition());
        assert_eq!(read.declaration(), app.plan.declaration());
        assert_eq!(read.plan().encode(), embedded);
        if target == "android" {
            let mut android =
                PlanFiles::from([("app.plan", original), ("app.collection", app.envelope)]);
            let bound = bind_plan("app.plan", &android, &embedded).unwrap();
            assert_eq!(bound["app.plan"], embedded);
            assert_eq!(bound["app.collection"], envelope);
            android.insert("app.plan", embedded.clone());
            assert!(bind_plan("app.plan", &android, &embedded).is_err());
        }
    }
}
