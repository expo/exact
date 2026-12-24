//! Sign the two prepared generations at the delivery boundary (LLP 1209.002.000 D3).
#[allow(dead_code)]
#[path = "../../../delivery/tests/common/mod.rs"]
pub(super) mod common;

use common::{blob, Fixture, SCHEMA};
use exact_delivery::host::{HostSession, SignedUpdateMetadata};
use exact_delivery::{encode_hex, PriorTermination};
use exact_op::Verdict;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

pub const CHECK: &str = "exact push --check --bootstrap delivery.json --recovery prior/update.json --candidate next/manifest.json";
pub(super) const STAGE: &str = "exact push --stage --bootstrap delivery.json --recovery prior/update.json --candidate next/update.json --out stage";
const STATE: &[u8] = br#"{"collections":{},"byte_store":{"min_reader_version":1,"written_version":1},"game_save":null}"#;
const PLAN: &[u8] = b"component Hello:\n  view:\n    text \"Hello world\"\n";

#[derive(Clone)]
pub struct Pair {
    files: Vec<(String, Vec<u8>)>,
    now: u64,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn bootstrap(f: &mut Fixture, now: u64, target: &str) -> serde_json::Value {
    f.root.issued_at = now - 15;
    f.root.expires_at = now + 3600;
    serde_json::json!({
        "domain": f.root.domain,
        "channel": f.root.channel,
        "origin": "https://updates.example/app",
        "root_version": f.root.version,
        "root_text": String::from_utf8(f.bootstrap().root_bytes).unwrap(),
        "target": target,
        "runtime_abi": f.envelope.runtime_abi,
        "plan_format": f.envelope.plan_format,
        "schema_version": SCHEMA
    })
}

pub(super) fn linux_bootstrap(f: &mut Fixture) -> serde_json::Value {
    let mut boot = bootstrap(f, now(), "linux");
    boot["runtime_abi"] = 1.into();
    boot["plan_format"] = exact_plan::FORMAT_VERSION.into();
    boot
}

impl Pair {
    fn archive<'a>(&'a self, record: &'a [u8]) -> Vec<(&'a str, &'a [u8])> {
        let mut files = self.inputs();
        files.extend([
            ("linked-expressions.json", record),
            ("App.app/App", b"release"),
            ("fleet.json",br#"[{"route":"ios","bootstrap":"delivery.json","recovery":"prior/update.json"}]"#),
            ("set.json",br#"{"fleet":"fleet.json","changes":[{"route":"ios","candidate":"next/update.json"}],"exclude":[]}"#),
        ]);
        files
    }

    fn ios_push(
        &self,
        command: &str,
        prefix: &str,
        record: &[u8],
    ) -> (exact_op::Envelope, super::Scratch) {
        let selection = selected_build(prefix, record);
        super::run(&format!("{command} {selection}"), &self.archive(record))
    }

    fn plans(f: &Fixture, bootstrap: Vec<u8>, prior: &[u8], edit: &[u8]) -> Self {
        let a = [("evolution.json", STATE), ("hello.plan", prior)];
        let b = [("evolution.json", STATE), ("hello.plan", edit)];
        Self::signed(f, f.root.issued_at + 15, bootstrap, [(1, &a), (2, &b)])
    }
    fn at(
        now: u64,
        target: &str,
        recovery_seq: u64,
        sequence: u64,
        wrong_base: bool,
        state: &[u8],
    ) -> Self {
        let mut f = Fixture::new();
        f.envelope.target = target.into();
        let mut boot = bootstrap(&mut f, now, target);
        boot["grants"] = serde_json::json!(f.envelope.grants);
        boot["linked_capabilities"] = serde_json::json!(f.envelope.linked_capabilities);
        let initial: &[u8] = if wrong_base {
            b"other plan"
        } else {
            b"initial plan"
        };
        Self::signed(
            &f,
            now,
            boot.to_string().into_bytes(),
            [
                (
                    recovery_seq,
                    &[("evolution.json", STATE), ("hello.plan", initial)],
                ),
                (sequence, &[("evolution.json", state), ("hello.plan", PLAN)]),
            ],
        )
    }

    pub(super) fn signed(
        f: &Fixture,
        now: u64,
        bootstrap: Vec<u8>,
        generations: [(u64, &[(&str, &[u8])]); 2],
    ) -> Self {
        let mut files = vec![("delivery.json".into(), bootstrap.clone())];
        for (dir, (seq, assets)) in ["prior", "next"].into_iter().zip(generations) {
            let then = if dir == "prior" { now - 10 } else { now };
            let signed = f.signed_with(
                seq,
                &f.manifest(assets),
                |t| {
                    t.issued_at = then - 2;
                    t.expires_at = now + 600;
                },
                |t| {
                    t.issued_at = then - 1;
                    t.expires_at = if dir == "prior" { then + 2 } else { now + 600 };
                },
            );
            files.push((format!("{dir}/manifest.json"), signed.manifest.clone()));
            let metadata = SignedUpdateMetadata {
                root_chain: vec![],
                timestamp: Some(String::from_utf8(signed.timestamp).unwrap()),
                targets: String::from_utf8(signed.targets).unwrap(),
                manifest: String::from_utf8(signed.manifest).unwrap(),
            };
            files.push((
                format!("{dir}/update.json"),
                serde_json::to_vec(&metadata).unwrap(),
            ));
            for (_, data) in assets {
                files.push((
                    format!("{dir}/blobs/{}", encode_hex(blob(data).sha256)),
                    data.to_vec(),
                ));
            }
        }
        Self { files, now }
    }

    pub fn valid() -> Self {
        Self::at(now(), "android-arm64", 1, 2, false, STATE)
    }

    pub fn inputs(&self) -> Vec<(&str, &[u8])> {
        self.files
            .iter()
            .map(|(p, b)| (p.as_str(), b.as_slice()))
            .collect()
    }
}

#[test]
fn ios_check_accepts_a_forma_length_alias_to_the_base_scale() {
    let app = include_bytes!("../../../engine/core-products/fixtures/length-alias/app.contract");
    let design = include_bytes!("../../../engine/core-products/fixtures/length-alias/app.forma");
    let files = [
        ("app.contract", app.as_slice()),
        ("app.forma", design.as_slice()),
    ];
    let (out, _) = super::run("exact check ios", &files);
    assert_eq!(out.verdict, Verdict::Pass, "{:?}", out.findings);
}

#[test]
fn the_staged_generation_opens_in_the_delivery_client() {
    assert!(exact_plan::Plan::decode(PLAN).is_err());
    for target in ["ios-arm64", "android-arm64"] {
        let pair = Pair::at(now(), target, 1, 2, false, STATE);
        let (check, _) = super::run(CHECK, &pair.inputs());
        assert_eq!(check.verdict, Verdict::Pass, "{:?}", check.findings);
        let command = format!(
            "{STAGE} --expect {}",
            check.result["comparison"].as_str().unwrap()
        );
        let (env, dir) = super::run(&command, &pair.inputs());
        assert_eq!(env.verdict, Verdict::Pass, "{:?}", env.findings);
        for receipt in [&check, &env] {
            assert_eq!(receipt.result["plan_decoding"], "pending");
            assert!(receipt.text.contains("Plan decoding pending"));
        }
        assert_eq!(env.result["state"], "staged");
        assert_eq!(env.result["release"]["sequence"], 2);
        assert_eq!(env.result["recovery"]["sequence"], 1);
        assert_eq!(env.result["target"], target);
        assert_eq!(env.artifacts.len(), 3);
        for artifact in &env.artifacts {
            let bytes = fs::read(dir.0.join(&artifact.path)).unwrap();
            assert_eq!(artifact.bytes, bytes.len() as u64);
            assert_eq!(artifact.revision, encode_hex(blob(&bytes).sha256));
        }
        let delivery = fs::read(dir.0.join("delivery.json")).unwrap();
        assert_eq!(
            env.result["bootstrap_sha256"],
            encode_hex(blob(&delivery).sha256)
        );
        let embedded = dir.0.join("embedded");
        fs::create_dir(&embedded).unwrap();
        let launch = || {
            HostSession::launch_bootstrap_assets_json(
                &delivery,
                dir.0.join("store"),
                embedded.clone(),
                b"{}",
                PriorTermination::Unknown,
            )
            .unwrap()
        };
        let mut host = launch();
        let head = fs::read(dir.0.join("stage/candidate.json")).unwrap();
        let origin = dir.0.join("static");
        let handoff =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../toolchain/expo_handoff.py");
        let prepared = std::process::Command::new("python3")
            .arg("-B")
            .arg(handoff)
            .arg("update")
            .arg(dir.0.join("stage"))
            .args(["--expect", &encode_hex(blob(&head).sha256), "--out"])
            .arg(&origin)
            .output()
            .unwrap();
        assert!(prepared.status.success(), "{:?}", prepared);
        let published = fs::read(origin.join("update.json")).unwrap();
        assert_eq!(head, published);
        let (id, blobs) = host.stage_metadata_json(&published, pair.now).unwrap();
        for b in blobs {
            let file = fs::File::open(origin.join("blobs").join(encode_hex(b.sha256))).unwrap();
            host.stage_blob_reader(id, b.sha256, file).unwrap();
        }
        host.activate(id, || Some(pair.now)).unwrap();
        drop(host);
        assert_eq!(launch().open_asset("hello.plan").unwrap(), PLAN);
        let argv = command
            .split_whitespace()
            .skip(1)
            .map(str::to_string)
            .collect::<Vec<_>>();
        let second = exact_cli::run(&argv, &dir.0);
        assert_ne!(second.verdict, Verdict::Pass);
        assert!(second.artifacts.is_empty());
        assert_eq!(fs::read(dir.0.join("stage/candidate.json")).unwrap(), head);
    }
}

#[test]
fn staging_refuses_changed_bytes_stale_recovery_and_incompatible_writes() {
    let incompatible = String::from_utf8(STATE.to_vec())
        .unwrap()
        .replace("written_version\":1", "written_version\":2");
    let pair = Pair::valid();
    let invalid = Pair::at(pair.now, "ios-arm64", 1, 2, false, incompatible.as_bytes());
    let (refused, _) = super::run(CHECK, &invalid.inputs());
    assert_ne!(refused.verdict, Verdict::Pass);
    assert!(refused.artifacts.is_empty());

    let checked = |pair: &Pair| {
        let (check, _) = super::run(CHECK, &pair.inputs());
        assert_eq!(check.verdict, Verdict::Pass, "{:?}", check.findings);
        format!(
            "{STAGE} --expect {}",
            check.result["comparison"].as_str().unwrap()
        )
    };
    let refuse_stage = |pair: &Pair, command: &str| {
        let (env, dir) = super::run(command, &pair.inputs());
        assert_ne!(env.verdict, Verdict::Pass);
        assert_ne!(env.exit_code, 4);
        assert!(env.artifacts.is_empty());
        assert!(!dir.0.join("stage").exists());
    };

    // Each signed refusal uses the digest of its own compatible preflight.
    let reversed = Pair::at(pair.now, "ios-arm64", 2, 1, false, STATE);
    refuse_stage(&reversed, &checked(&reversed));
    let expired = Pair::at(pair.now - 700, "android-arm64", 1, 2, false, STATE);
    refuse_stage(&expired, &checked(&expired));

    // Change only one input after checking the exact same bytes.
    let command = checked(&pair);
    let other = Pair::at(pair.now, "android-arm64", 1, 2, true, STATE);
    refuse_stage(&other, &command);
    for name in [
        "next/update.json",
        "prior/update.json",
        "delivery.json",
        "next/blobs/",
        "prior/blobs/",
    ] {
        let mut pair = pair.clone();
        let bytes = &mut pair
            .files
            .iter_mut()
            .rev()
            .find(|(p, _)| p.starts_with(name))
            .unwrap()
            .1;
        bytes.push(b'!');
        refuse_stage(&pair, &command);
    }
}

#[test]
fn unsigned_preflight_names_the_exact_manifest_for_the_signer() {
    let data = Pair::valid();
    let cmd = CHECK;
    let (env, dir) = super::run(cmd, &data.inputs());
    assert_eq!(env.verdict, Verdict::Pass, "{:?}", env.findings);
    assert!(env.artifacts.is_empty());
    assert_eq!(env.result["state"], "checked");
    assert!(env.result["release"].is_null());
    let bytes = fs::read(dir.0.join("next/manifest.json")).unwrap();
    assert_eq!(
        env.result["manifest_sha256"],
        encode_hex(blob(&bytes).sha256)
    );
    assert_eq!(env.result["manifest_bytes"], bytes.len() as u64);
    let other = Pair::at(data.now, "android-arm64", 1, 2, true, STATE);
    assert_ne!(
        super::run(cmd, &other.inputs()).0.result["comparison"],
        env.result["comparison"]
    );
    assert_ne!(
        super::run(&format!("{cmd} --stage --out stage"), &data.inputs())
            .0
            .verdict,
        Verdict::Pass
    );
}

fn ios_repair(out: &exact_op::Envelope, parts: &[&str]) {
    let json = serde_json::to_value(&out.findings[0]).unwrap();
    let repair = json["expected"].as_str().unwrap_or_default();
    for part in parts {
        assert!(repair.contains(part), "missing {part} in {json}");
    }
    assert!(out.findings[0].message.contains(repair));
    let text = exact_cli::render::envelope(out);
    assert_eq!(text.matches(repair).count(), 1, "{text}");
}

#[test]
fn ios_paste_refusal_distinguishes_text_from_image_attachments() {
    let source = r#"component App:
  state draft = ""
  state count = 0
  action edit(value: string):
    draft = value
  action pasted:
    count = count + 1
  action picked(files: Picked[]):
    count = files.length
  view:
    column:
      textarea value=draft input=edit paste=pasted placeholder="Note" aria-label="Note"
"#;
    let check = |source: &str| {
        super::run(
            "exact check ios --json",
            &[("app.contract", source.as_bytes())],
        )
        .0
    };
    let out = check(source);
    assert_eq!(out.exit_code, 1);
    assert_eq!(
        out.findings[0].actual.as_deref(),
        Some("handlers.event.paste")
    );
    let range = out.findings[0].range.as_ref().unwrap();
    assert_eq!(&source[range.start..range.end], "paste");
    let picker = r#"input type="file" accept="image/*" change=picked"#;
    ios_repair(
        &out,
        &["`input`", "`change`", "pasted text", "image picker", picker],
    );
    for handler in ["input=edit", "change=edit"] {
        let text = source.replace("input=edit paste=pasted", handler);
        let out = check(&format!(
            r#"{text}      {picker} aria-label="Attach image""#
        ));
        assert_eq!(out.exit_code, 0, "{:?}", out.findings);
    }
}

#[test]
fn named_checks_report_the_missing_account_door_before_a_missing_grant() {
    let source = br#"source read(id: string) -> string:
  url "https://example.test/{id}"
  header "X-Session" "{secret:app.session}"
component App:
  resource result = read("self") as shape string
  view:
    text result
"#;
    let manifest = include_bytes!("../../../web/tests/auth-cookie/app.json");
    let files = [("app.contract", source.as_slice()), ("app.json", manifest)];
    let (neutral, _) = super::run("exact check", &files);
    assert_eq!(neutral.verdict, Verdict::Findings);
    assert!(neutral.findings[0]
        .message
        .contains("secret.keep app.session"));
    for host in ["macos", "ios", "android", "linux", "windows", "web"] {
        let (out, _) = super::run(&format!("exact check {host}"), &files);
        assert_eq!(out.verdict, Verdict::Findings);
        let [finding] = out.findings.as_slice() else {
            panic!("{host}: {:?}", out.findings);
        };
        let remedy = if host == "web" {
            "auth.web"
        } else {
            "partition account"
        };
        assert!(
            finding.message.contains(host)
                && finding.message.contains("cannot fill")
                && finding.message.contains(remedy),
            "{finding:?}"
        );
        let range = finding.range.as_ref().unwrap();
        assert_eq!(&source[range.start..range.end], b"header");
    }
}

#[test]
fn apple_collection_preflight_selects_the_standalone_product() {
    let source = include_bytes!("../../../apps/notes/release/app.contract").as_slice();
    let manifest = include_bytes!("../../../apps/notes/release/app.json").as_slice();
    let unsigned = include_bytes!("../../../apps/notes/fixtures/local/app.json").as_slice();
    // A placeholder leaves the collection as the one finding.
    let local = include_str!("../../../apps/notes/fixtures/local/app.contract").replace(
        "aria-label=\"New note\"",
        "placeholder=\"New note\" aria-label=\"New note\"",
    );
    let account = [("app.contract", source), ("app.json", manifest)];
    let bundled = [account[0], account[1], ("app.ibc", &b"fixture"[..])];
    let local_app = [("app.contract", local.as_bytes()), ("app.json", unsigned)];
    let refused = |files: super::Files<'_>| {
        let (out, _) = super::run("exact check ios --json", files);
        assert_eq!(out.verdict, Verdict::Findings);
        assert_eq!(out.findings.len(), 1, "{:?}", out.findings);
        let range = out.findings[0].range.as_ref().unwrap();
        assert_eq!(range.file, "app.contract");
        assert!(files[0].1[range.start..].starts_with(b"collection notes"));
        out
    };
    let out = refused(&local_app);
    ios_repair(
        &out,
        &[
            "same id, fields and order",
            "partition account keep-sealed",
            "exactAccount()",
            "oauth2-pkce",
            "`auth` block of `app.json`",
        ],
    );
    assert!(out.next.is_empty());
    assert!(refused(&bundled).findings[0]
        .message
        .contains("loose `app.ibc`"));
    let (supported, _) = super::run("exact check ios", &account);
    assert_eq!(supported.verdict, Verdict::Pass, "{supported:?}");

    let notes = std::str::from_utf8(source).unwrap();
    let ungranted = notes.replace("secret:auth.access_token", "secret:other.token");
    let files = [("app.contract", ungranted.as_bytes()), account[1]];
    let (out, _) = super::run("exact check ios", &files);
    assert_eq!(out.verdict, Verdict::Findings);
    assert!(out.findings[0].message.contains("secret.keep other.token"));

    let installation = notes.replace("  partition account keep-sealed\n", "");
    for host in ["ios", "macos"] {
        let files = [("app.contract", installation.as_bytes()), account[1]];
        let (out, _) = super::run(&format!("exact check {host}"), &files);
        assert_eq!(out.verdict, Verdict::Findings, "{out:?}");
        let finding = &out.findings[0];
        assert!(finding.message.contains("cannot fill"), "{finding:?}");
        let range = finding.range.as_ref().unwrap();
        assert_eq!(&installation[range.start..range.end], "header");
    }

    let (supported, local_scratch) = super::run("exact check macos", &local_app);
    assert_eq!(supported.verdict, Verdict::Pass, "{supported:?}");
    let (_, _, envelope) = exact_macos::build::compile_app_or_origin(&local_scratch.0).unwrap();
    let compiled =
        contract::compile_path_collection_mapped(&local_scratch.0.join("app.contract")).unwrap();
    assert_eq!(envelope.as_ref(), Some(&compiled.envelope));

    let (supported, scratch) = super::run("exact check macos", &account);
    assert_eq!(supported.verdict, Verdict::Pass, "{supported:?}");
    let (_, _, envelope) = exact_macos::build::compile_app_or_origin(&scratch.0).unwrap();
    assert!(envelope.is_some());

    // The parser rejects a served account before either host selects an archive.
    let served = br#"type Note = { id: string }
source rows() -> Note[]:
  url "https://example.org/notes"
collection notes: Note key id from rows():
  order (id)
  partition account keep-sealed
component Notes:
  view:
    text "Notes"
"#;
    let (out, _) = super::run("exact check macos", &[("app.contract", served), account[1]]);
    let error = &out.findings[0];
    assert!(
        error.message.contains("only an `origin` collection"),
        "{error:?}"
    );
    let start = error.range.as_ref().unwrap().start;
    assert!(served[start..].starts_with(b"partition account"));

    let refuse = |files: super::Files<'_>, reason: &str| {
        let (refused, scratch) = super::run("exact check macos", files);
        assert_eq!(refused.verdict, Verdict::Findings, "{reason}: {refused:?}");
        let finding = &refused.findings[0];
        assert!(finding.message.contains(reason), "{reason}: {finding:?}");
        let range = finding.range.as_ref().unwrap();
        assert_eq!(range.file, "app.contract");
        assert!(files[0].1[range.start..].starts_with(b"collection notes"));
        let build = exact_macos::build::compile_app_or_origin(&scratch.0).unwrap_err();
        assert_eq!(build, finding.message);
    };
    refuse(&bundled, "bundled `app.ibc`");
    let window = "one window";
    let inputs = "Remove delivery.json";
    let native = "supports plain text";
    for file in ["delivery.json", "app.ts"] {
        refuse(&[account[0], account[1], (file, b"")], inputs);
    }
    use serde_json::json;
    for (path, value, reason) in [
        ("/host/macos/window/keepRunning", json!(true), window),
        ("/host/macos/activationPolicy", json!("accessory"), window),
        (
            "/host/macos/workspace",
            json!({
                "panes":["a","b"], "dividers":["c"], "rows":"d",
                "documentField":"e", "documentTitle":"f"
            }),
            window,
        ),
        (
            "/launch_handler",
            json!({"client_mode":"navigate-new"}),
            window,
        ),
        ("/worlds", json!({"game":"game"}), inputs),
        ("/host/macos/store", json!(true), inputs),
    ] {
        let mut config: serde_json::Value = serde_json::from_slice(manifest).unwrap();
        let (parent, key) = path.rsplit_once('/').unwrap();
        config.pointer_mut(parent).unwrap()[key] = value;
        refuse(
            &[
                account[0],
                ("app.json", &serde_json::to_vec(&config).unwrap()),
            ],
            reason,
        );
    }
    let viewport = r#"type Viewport = { prefersColorScheme: string }
component Notes:
  resource vp = exactViewport() as shape Viewport
  derive scheme = vp.prefersColorScheme"#;
    let change = |from: &str, to: &str, reason| {
        let changed = notes.replace(from, to);
        refuse(&[("app.contract", changed.as_bytes()), account[1]], reason);
    };
    change(
        "input=typeDraft",
        "input=typeDraft submit=add",
        "a field's `submit` handler",
    );
    let column = "column gap=8:";
    change(
        column,
        "column:\n      link href=\"/\" target=\"_blank\":\n        text \"Open\"",
        window,
    );
    for (from, to) in [
        (
            column,
            "column:\n      link href=\"/\":\n        text \"Open\"",
        ),
        (
            "action signIn:",
            "action signIn:\n    openURL(\"https://example.org/\")",
        ),
        ("font-weight=500", "font-family=\"Menlo\""),
        ("whoAmI() when", "readProfile() when"),
        (
            column,
            "main navigationKey=`${top(nav).id}` navigate=typeDraft:",
        ),
        (
            column,
            "column:\n      iframe \"data:text/html,Hello\" sandbox=\"\"",
        ),
        (
            column,
            "column:\n      video src=\"https://example.org/a.mp4\"",
        ),
        ("press=signIn", "press=signIn aria-keyshortcuts=\"Meta+S\""),
        ("component Notes:", viewport),
    ] {
        change(from, to, native);
    }
}

#[test]
fn seeded_account_typescript_call_selects_the_host_product() {
    let notes = include_str!("../../../apps/notes/release/app.contract");
    let source = notes.replace(
        "  resource wall",
        "  resource label = heading() as shape string else empty()\n  resource wall",
    );
    let files: super::Files = &[
        ("app.contract", source.as_bytes()),
        (
            "app.json",
            include_bytes!("../../../apps/notes/release/app.json"),
        ),
        ("app.ts", b"export function heading() { return 'Notes' }"),
    ];
    let (mac, _) = super::run("exact check macos", files);
    assert_eq!(mac.verdict, Verdict::Findings, "{:?}", mac.findings);
    let why = &mac.findings[0].message;
    assert!(why.contains("Remove delivery.json, app.ts"), "{why}");
    if cfg!(target_os = "macos") {
        let (build, dir) = super::run("exact build macos --unsigned", files);
        assert_eq!(build.verdict, Verdict::Findings, "{build:?}");
        assert_eq!(&build.findings[0].message, why);
        assert_eq!(build.findings[0].range, mac.findings[0].range);
        assert!(!dir.0.join(".exact/build/macos").exists());
    }
    let range = mac.findings[0].range.as_ref().unwrap();
    assert_eq!(range.file, "app.contract");
    assert!(source[range.start..].starts_with("collection notes"));
    if exact_js_ts_build::Tools::resolve().is_ok() {
        let (linux, _) = super::run("exact check linux", files);
        assert_eq!(linux.verdict, Verdict::Pass, "{:?}", linux.findings);
    }
    let (ios, _) = super::run("exact check ios", files);
    assert_eq!(ios.verdict, Verdict::Pass, "{:?}", ios.findings);
    for command in ["exact check", "exact verify"] {
        let (all, _) = super::run(command, files);
        assert_eq!(
            all.verdict,
            Verdict::Findings,
            "{command}: {:?}",
            all.findings
        );
        assert!(all
            .findings
            .iter()
            .any(|d| d.message == format!("[macos] {why}")));
        assert!(!all.findings.iter().any(|d| d.message.starts_with("[ios]")));
    }

    let missing = &files[..2];
    let (ios, _) = super::run("exact check ios", missing);
    assert_eq!(ios.verdict, Verdict::Findings, "{:?}", ios.findings);
    let (mac, _) = super::run("exact check macos", missing);
    assert_eq!(mac.verdict, Verdict::Findings, "{:?}", mac.findings);
    let finding = &ios.findings[0];
    let range = finding.range.as_ref().unwrap();
    assert_eq!(range.file, "app.contract");
    assert_eq!(&source[range.start..range.end], "heading");
    assert!(finding.message.contains("app.ibc"));
    assert!(finding.message.contains("export `heading` from `app.ts`"));
    for command in ["exact check", "exact verify"] {
        let (all, _) = super::run(command, missing);
        assert_eq!(
            all.verdict,
            Verdict::Findings,
            "{command}: {:?}",
            all.findings
        );
        for (host, expected) in [("ios", finding), ("macos", &mac.findings[0])] {
            assert!(
                all.findings.iter().any(|d| d.message.contains(host)
                    && d.message.ends_with(&expected.message)
                    && d.range == expected.range),
                "{command}: {:?}",
                all.findings
            );
        }
    }
}

#[cfg(unix)]
#[path = "sets.rs"]
mod sets;

#[test]
fn ios_delivery_check_requires_signed_delivery_and_takes_no_origin() {
    let source = b"component App:\n  action check:\n    deliveryCheck()\n  view:\n    button \"Check\" press=check\n";
    let pair = Pair::at(now(), "ios-arm64", 1, 2, false, STATE);
    let signed = pair
        .inputs()
        .into_iter()
        .find(|f| f.0 == "delivery.json")
        .unwrap()
        .1;
    use super::run;
    let check = |app: &[u8], bootstrap: Option<&[u8]>| {
        let mut files = vec![("app.contract", app)];
        if let Some(bytes) = bootstrap {
            files.push(("delivery.json", bytes));
        }
        run("exact check ios", &files).0
    };
    let valid = check(source, Some(signed));
    assert_eq!(valid.exit_code, 0, "{:?}", valid.findings);
    for bootstrap in [None, Some(&b"{}"[..])] {
        let refused = check(source, bootstrap);
        assert_eq!(refused.exit_code, 1);
        let error = super::finding(&refused, "command.deliveryCheck").unwrap();
        assert!(error.message.contains("delivery.json"), "{error:?}");
        assert_eq!(
            super::finding_sites(&refused, "command.deliveryCheck"),
            [("app.contract", 3)]
        );
    }
    let status = b"type Update = { checkStatus: string }\ncomponent App:\n  resource update = exactDelivery() as shape Update\n  view:\n    text update.checkStatus\n";
    assert_eq!(check(status, Some(signed)).exit_code, 0);
    let refused = check(status, None);
    let error = super::finding(&refused, "resource.exactDelivery").unwrap();
    assert!(error.message.contains("delivery.json"), "{error:?}");
    let argument = String::from_utf8_lossy(source)
        .replace("deliveryCheck()", "deliveryCheck(\"https://example.com/\")");
    assert_eq!(check(argument.as_bytes(), Some(signed)).exit_code, 1);
    assert_eq!(
        run("exact check macos", &[("app.contract", source)])
            .0
            .exit_code,
        1
    );
}

const IOS_COMMANDS: &[(&str, &str)] = &[
    (CHECK, STAGE),
    #[cfg(unix)]
    (
        "exact push --set set.json --out origin --check",
        "exact push --set set.json --out origin --publish",
    ),
];

const COVERAGE: [&str; 3] = ["ios_expressions", "ios_styles", "ios_tables"];

fn coverage(out: &exact_op::Envelope, statuses: [&str; 3]) {
    assert_eq!(out.result["plan_decoding"], "pending");
    for (key, status) in COVERAGE.into_iter().zip(statuses) {
        assert_eq!(
            out.result[key]["status"], status,
            "{key}: {:?}",
            out.receipt.argv
        );
    }
}

fn ios_fixture() -> (Fixture, Vec<u8>) {
    const TARGET: &str = "ios-arm64";
    let mut f = Fixture::new();
    f.envelope.target = TARGET.into();
    f.envelope.plan_format = exact_plan::FORMAT_VERSION;
    f.envelope.runtime_abi = 1;
    f.envelope.grants.clear();
    f.envelope.linked_capabilities.clear();
    let mut boot = bootstrap(&mut f, now(), TARGET);
    boot["origin"] = "https://updates.example/live/ios.json".into();
    (f, boot.to_string().into_bytes())
}

fn build_record(plan: &[u8], bootstrap: &[u8]) -> exact_apple_tool::build::delivery::BuildRecord {
    use exact_apple_tool::build::delivery::{BuildRecord, LinkedValues};
    let plan = exact_plan::Plan::decode(plan).unwrap();
    let mut source = exact_core_link::emit_uikit(&plan, false, false, true, false).unwrap();
    let links = LinkedValues::collect(&plan, false, &mut source).unwrap();
    BuildRecord::new(b"release", Some(bootstrap), links)
}

fn selected_build(prefix: &str, raw: &[u8]) -> String {
    format!(
        "--ios-build {prefix}{}:App.app/App",
        encode_hex(blob(raw).sha256)
    )
}

#[test]
fn seeded_ios_expression_coverage_follows_the_release_linker() {
    use super::{run, Scratch};
    use serde_json::json;
    let (f, bootstrap) = ios_fixture();
    let source = r#"component App:
  state count = 1
  view:
    column:
      text t("greeting")
      text t("greeting")
"#;
    for translated in [true, false] {
        let dir = Scratch::new(&[("strings/en.json", br#"{"greeting":"Hello"}"#)]);
        if translated {
            fs::write(dir.0.join("strings/fr.json"), br#"{"greeting":"Bonjour"}"#).unwrap();
        }
        let compile = |text: &str| {
            let path = dir.0.join("app.contract");
            fs::write(&path, text).unwrap();
            contract::compile_path(&path).unwrap().encode()
        };
        let prior = compile(source);
        let next = compile(&source.replace("t(\"greeting\")", "\"Hello\""));
        let pair = Pair::plans(&f, bootstrap.clone(), &prior, &next);
        // Keep the v2 behavior for existing archives.
        let mut record = build_record(&prior, &bootstrap);
        let v3_links = serde_json::to_value(&record.links).unwrap();
        record.version = 2;
        record.links.table_ids = None;
        let exe = b"release";
        let raw = serde_json::to_vec(&record).unwrap();
        let files = pair.archive(&raw);
        let full = selected_build("", &raw);
        let select = selected_build("v2:", &raw);
        let check = format!("{CHECK} {select}");
        let (unchecked, _) = run(CHECK, &files);
        assert_eq!(unchecked.verdict, Verdict::Pass);

        let refused = |cmd: &str, files: super::Files, reason: &str| {
            let (out, dir) = run(cmd, files);
            assert_eq!(out.verdict, Verdict::Findings, "{out:?}");
            assert!(out.findings[0].message.contains(reason), "{out:?}");
            if reason.contains("body-unlinked") {
                coverage(&out, ["refused", "partial", "not checked"]);
                assert_eq!(out.result["ios_expressions"]["missing_uses"], 3);
            } else {
                coverage(&out, ["not checked"; 3]);
            }
            assert!(!dir.0.join("stage").exists() && !dir.0.join("origin").exists());
        };
        let mut absent = files.clone();
        absent.retain(|f| f.0 != "linked-expressions.json");
        refused(&check, &absent, "not checked");
        let wrong_record = |other: serde_json::Value, reason: &str| {
            let raw = other.to_string().into_bytes();
            let select = selected_build("v2:", &raw);
            refused(&format!("{CHECK} {select}"), &pair.archive(&raw), reason);
        };
        if translated {
            let mut edited = serde_json::to_value(&record).unwrap();
            let keys = edited["links"]["bodies"].as_array_mut().unwrap();
            keys.insert(3, json!([2, 4, 0, 0, 0, 40]));
            keys.insert(5, json!([2, 6, 0, 0, 0, 40]));
            let bytes = serde_json::to_vec(&edited).unwrap();
            refused(&check, &pair.archive(&bytes), "Record digest mismatch");
            let mut old = serde_json::to_value(&record).unwrap();
            old["version"] = json!(1);
            old["bodies"] = old.as_object_mut().unwrap().remove("links").unwrap()["bodies"].take();
            wrong_record(old, "version 2");
        }
        let mut damaged = files.clone();
        let mut bad = next.clone();
        bad[0] ^= 1;
        damaged
            .iter_mut()
            .find(|(path, bytes)| path.starts_with("next/") && *bytes == next)
            .unwrap()
            .1 = &bad;
        refused(&check, &damaged, "blob SHA-256 mismatch");
        for &(op, write) in IOS_COMMANDS {
            let local_set = op != CHECK;
            refused(&format!("{op} {full}"), &files, "v2 record");
            let check = format!("{op} {select}");
            if translated {
                let problem = "evaluator.body-unlinked: 3 uses";
                refused(&check, &files, problem);
                // Report the missing uses even when set approval is stale.
                let stale = "0".repeat(64);
                let ok = if local_set {
                    &stale
                } else {
                    unchecked.result["comparison"].as_str().unwrap()
                };
                refused(&format!("{write} {select} --expect {ok}"), &files, problem);
                continue;
            }
            let (out, _) = run(&check, &files);
            assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
            coverage(&out, ["checked", "partial", "not checked"]);
            assert!(out.text.contains("style coverage partial"));
            let excluded = json!([
                "other style readers, including display scope and paint options",
                "runtime results of open style expressions, animation playback and layout admission",
                "other plan decoder limits",
                "native providers",
                "imported modules",
                "bytecode execution (app.ibc)",
                "origin collection writes",
                "other installed builds",
                "Android",
                "update safety"
            ]);
            for key in COVERAGE {
                let detail = &out.result[key];
                assert_eq!(detail["builds"], 1);
                assert_eq!(detail["executable_sha256"], encode_hex(blob(exe).sha256));
                assert_eq!(detail["not_checked"], excluded);
            }

            let approval = out.result["comparison"].as_str().unwrap();
            let write = format!("{write} --expect {approval}");
            refused(&format!("{write} {full}"), &files, "v2 record");
            assert_ne!(run(&write, &files).0.verdict, Verdict::Pass);
            let (out, dir) = run(&format!("{write} {select}"), &files);
            assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
            coverage(&out, ["checked", "partial", "not checked"]);
            let file = if local_set {
                let mut replay = out.receipt.argv[1..].to_owned();
                assert_eq!(exact_cli::run(&replay, &dir.0).verdict, Verdict::Pass);
                let pin = replay.iter_mut().find(|s| s.starts_with("v2:")).unwrap();
                *pin = pin[3..].to_owned();
                let out = exact_cli::run(&replay, &dir.0);
                assert_eq!(out.verdict, Verdict::Findings, "{out:?}");
                assert!(out.findings[0].message.contains("v2 record"), "{out:?}");
                "origin/current/ios.json"
            } else {
                "stage/candidate.json"
            };
            assert!(dir.0.join(file).is_file(), "{file}");
        }
        let invalid = "version 2 or 3";
        let exe = json!(record.executable_sha256);
        let boot = json!(record.bootstrap_sha256);
        for (key, value, error) in [
            ("executable_sha256", boot, "Executable digest mismatch"),
            ("bootstrap_sha256", exe, "Bootstrap digest mismatch"),
            ("version", json!(3), invalid),
            ("links", v3_links, invalid),
        ] {
            let mut other = serde_json::to_value(&record).unwrap();
            other[key] = value;
            wrong_record(other, error);
        }
    }
}

#[test]
fn unselected_build_preserves_the_mobile_receipt() {
    let pair = Pair::valid();
    let (out, _) = super::run(CHECK, &pair.inputs());
    assert_eq!(out.verdict, Verdict::Pass);
    for key in COVERAGE {
        assert!(out.result.get(key).is_none(), "{key}");
    }
    assert!(out.receipt.input["args"].get("ios-build").is_none());
    assert!(!out.text.contains("expression coverage"));
}

#[test]
fn large_plan_keeps_its_linked_expressions() {
    let (f, bootstrap) = ios_fixture();
    let mut plan =
        contract::compile("component App:\n  state n = 1\n  view:\n    text n\n").unwrap();
    let small = plan.encode();
    let mut raw = serde_json::to_vec(&build_record(&small, &bootstrap)).unwrap();
    // An authenticated record can also exceed the release document limit.
    raw.resize((64 << 20) + 1, b' ');
    plan.strings.push("x".repeat(64 << 20));
    let large = plan.encode();
    assert!(large.len() > 64 << 20);
    let pair = Pair::plans(&f, bootstrap, &small, &large);
    let (out, _) = pair.ios_push(CHECK, "", &raw);
    assert_eq!(out.verdict, Verdict::Pass, "{:?}", out.findings);
}

#[cfg(unix)]
#[test]
fn android_first_cannot_stage_a_set_before_ios_coverage() {
    use super::run;
    use serde_json::json;
    let mut android = Pair::valid();
    let mut boot: serde_json::Value = serde_json::from_slice(&android.files[0].1).unwrap();
    boot["origin"] = json!("https://updates.example/live/android.json");
    android.files[0].1 = boot.to_string().into_bytes();
    for (name, _) in &mut android.files {
        *name = format!("android/{name}");
    }
    let (f, bootstrap) = ios_fixture();
    let plan = contract::compile("component App:\n  state n = 1\n  view:\n    text n\n")
        .unwrap()
        .encode();
    let ios = Pair::plans(&f, bootstrap.clone(), &plan, &plan);
    let mut record = build_record(&plan, &bootstrap);
    record.links.bodies.clear();
    let raw = serde_json::to_vec(&record).unwrap();
    let mut files = ios.inputs();
    files.extend(android.inputs());
    files.push(("App.app/App", b"release"));
    files.push(("linked-expressions.json", &raw));
    files.push(("fleet.json", br#"[
        {"route":"android","bootstrap":"android/delivery.json","recovery":"android/prior/update.json"},
        {"route":"ios","bootstrap":"delivery.json","recovery":"prior/update.json"}
    ]"#));
    files.push((
        "set.json",
        br#"{"fleet":"fleet.json","changes":[
        {"route":"android","candidate":"android/next/update.json"},
        {"route":"ios","candidate":"next/update.json"}
    ],"exclude":[]}"#,
    ));
    let cmd = "exact push --set set.json --out origin";
    let (check, _) = run(&format!("{cmd} --check"), &files);
    assert_eq!(check.verdict, Verdict::Pass, "{:?}", check.findings);
    let expected = check.result["comparison"].as_str().unwrap();
    let (out, dir) = run(
        &format!(
            "{cmd} --publish --expect {expected} {}",
            selected_build("", &raw)
        ),
        &files,
    );
    assert!(
        out.findings[0].message.contains("body-unlinked"),
        "{:?}",
        out.findings
    );
    assert!(!dir.0.join("origin").exists());
}

#[test]
fn seeded_ios_style_coverage_follows_the_release_linker() {
    let source = r#"component App:
  state count = 1
  view:
    column padding-top=24:
      text (count == 1 ? "Today" : "Away")
"#;
    let top = source.replace("24", r#""env(safe-area-inset-top)""#);
    let bottom = top.replace("inset-top", "inset-bottom");
    let template = source.replace("padding-top=24", "width=`calc(10vw + ${count}px)`");
    let two = top.replace(
        "text (",
        "column padding-top=\"env(safe-area-inset-top)\":\n        text (",
    );
    let scalar = source.replace(r#"(count == 1 ? "Today" : "Away")"#, "`${count}px`");
    let animation = r#"keyframes fade:
  from opacity=0
  to opacity=1
component App:
  view:
    box animation="fade 200ms linear forwards"
"#;
    let grid = r#"component App:
  state wide = true
  view:
    column:
      view display="grid" grid-template-columns="1fr"
      view display="grid" grid-template-columns="2fr"
      text (wide ? "2fr" : "1fr")
"#;
    let spacing = scalar.replace("padding-top=24", r#"letter-spacing="2px""#);
    let pixels = spacing.replace("letter-spacing", "padding-top");
    let gap = scalar.replace("padding-top=24", "gap=`calc(10vw + ${count}px)`");
    let moved = two.replace("inset-top", "inset-bottom");
    let wider = template.replace("10vw", "20vw");
    let padding = scalar.replace("24", "`${count}px`");
    let edge = padding.replace("padding-top", "border-top-width");
    let height = padding.replace("padding-top", "line-height");
    let tracks = grid.replacen("=\"2fr\"", "=(wide ? \"2fr\" : \"1fr\")", 1);
    let stop = animation.replace("to opacity=1", "to opacity=0.5");
    let rem = spacing.replace("2px", "1rem");
    for (base, edit, property, missing_bodies, missing_styles) in [
        (source, top.clone(), "padding-top", 2, 1),
        (top.as_str(), bottom, "padding-top", 0, 1),
        (&template, wider, "width", 0, 1),
        (&two, moved, "padding-top", 0, 2),
        (&padding, edge, "border-top-width", 0, 1),
        (&scalar, padding.clone(), "padding-top", 0, 1),
        (&scalar, height, "line-height", 0, 1),
        (grid, tracks, "grid-template-columns", 0, 1),
        (animation, stop, "animation", 0, 1),
        (&spacing, rem, "letter-spacing", 0, 1),
        (&pixels, spacing.clone(), "letter-spacing", 0, 1),
    ] {
        requires_a_new_ios_build(base, &edit, |out| {
            let why = &out.findings[0].message;
            assert!(
                why.contains("style.value-unlinked") && why.contains(property),
                "{why}"
            );
            assert_eq!(
                out.result["ios_expressions"]["missing_uses"],
                missing_bodies
            );
            assert_eq!(out.result["ios_styles"]["missing_bindings"], missing_styles);
            let bodies = if missing_bodies == 0 {
                "checked"
            } else {
                "refused"
            };
            coverage(out, [bodies, "refused", "checked"]);
        });
    }

    // No matching build exists for this edit. The linker rejects the gap itself.
    let (f, bootstrap) = ios_fixture();
    let [old, edit] = [scalar, gap].map(|s| contract::compile(&s).unwrap().encode());
    let pair = Pair::plans(&f, bootstrap.clone(), &old, &edit);
    let raw = serde_json::to_vec(&build_record(&old, &bootstrap)).unwrap();
    let (out, _) = pair.ios_push(CHECK, "", &raw);
    assert_eq!(out.verdict, Verdict::Findings);
    coverage(&out, ["not checked"; 3]);
    let why = &out.findings[0].message;
    assert!(
        why.contains("not checked") && why.contains("gap") && why.contains("pixel"),
        "{why}"
    );
}

// A matching build must pass. The same signed edit must fail each
// check against the old build before either command writes to disk.
fn requires_a_new_ios_build(from: &str, to: &str, refused: impl Fn(&exact_op::Envelope)) {
    let (f, bootstrap) = ios_fixture();
    let [a, b] = [from, to].map(|s| contract::compile(s).unwrap().encode());
    let [old, new] = [&a, &b].map(|p| serde_json::to_vec(&build_record(p, &bootstrap)).unwrap());
    let pair = Pair::plans(&f, bootstrap, &a, &b);
    for &(check, write) in IOS_COMMANDS {
        let (out, _) = pair.ios_push(check, "", &new);
        assert_eq!(out.verdict, Verdict::Pass, "{out:?}");
        coverage(&out, ["checked", "partial", "checked"]);
        let approval = out.result["comparison"].as_str().unwrap();
        let write = format!("{write} --expect {approval}");
        // Allowing a v2 pin on older releases cannot bypass a v3 table check.
        for (cmd, prefix) in [(check, ""), (&write, ""), (&write, "v2:")] {
            let (out, dir) = pair.ios_push(cmd, prefix, &old);
            assert_eq!(out.verdict, Verdict::Findings, "{out:?}");
            refused(&out);
            assert!(!dir.0.join("stage").exists() && !dir.0.join("origin").exists());
        }
    }
}

#[test]
fn making_a_read_live_needs_a_release_with_its_reader() {
    let ask = r#"type Room = { title: string }
source room() -> Room:
  url "https://rooms.example/current"
component App:
  resource current = room() as shape Room else empty(title="Reading the title")
  view:
    text current.title
"#;
    let watch = ask.replace("component App:", "  live\ncomponent App:");
    requires_a_new_ios_build(ask, &watch, |out| {
        assert_eq!(out.result["ios_expressions"]["missing_uses"], 0);
        assert_eq!(out.result["ios_styles"]["missing_bindings"], 0);
        coverage(out, ["checked", "partial", "refused"]);
        assert_eq!(out.result["ios_tables"]["first_unreadable"], "lives");
        assert!(out.findings[0].message.contains("lives table"));
    });
}
