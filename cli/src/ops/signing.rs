//! Offline delivery commands (LLP 1172.014 E5).
#[path = "../../../tools/signing.rs"]
pub(super) mod signer;

use exact_diag::{ids, Diagnostic};
use exact_op::{Outcome, Request};
use serde_json::json;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn offline(request: &Request, run: impl FnOnce(&Path, u64) -> signer::Result<Outcome>) -> Outcome {
    let input = Path::new(request.target.as_deref().unwrap());
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(Into::into)
        .and_then(|now| run(input, now.as_secs()))
        .unwrap_or_else(|error| {
            Outcome::refused(vec![Diagnostic::new(ids::SIGN_REFUSED, error.to_string())
                .lost("Nothing was published. Check the output directory before retrying.")
                .fix(super::help::step(request.verb, "Review the signing inputs"))])
        })
}

pub fn keys(request: &Request) -> Outcome {
    offline(request, |config, now| {
        let dir = Path::new(request.string("out").unwrap());
        signer::keys(
            &request.cwd.join(dir),
            &request.cwd.join(config),
            now,
            request.flag("signed-head"),
        )?;
        let path = dir.join("delivery.json");
        Ok(Outcome {
            result: json!({"bootstrap": path}),
            text: format!(
                "Copy {} into the app. Keep the keys private and root.pk8 offline.",
                path.display()
            ),
            ..Outcome::default()
        })
    })
}

/// Needs files alone, so the root key can stay on a machine without a network.
pub fn renew(request: &Request) -> Outcome {
    offline(request, |bootstrap, now| {
        let dir = Path::new(request.string("keys").unwrap());
        let change = signer::roots::Change {
            signed_head: request.flag("signed-head"),
            root_key: request.flag("new-root-key"),
            release_keys: request.flag("new-release-keys"),
        };
        let done = signer::roots::renew(
            &request.cwd.join(dir),
            &request.cwd.join(bootstrap),
            change,
            now,
        )?;
        let version = done.version;
        let files: Vec<_> = done
            .release_files
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        let path = dir.join("delivery.json");
        let mut text = format!(
            "Root {version} is valid for 90 days. Copy {} into the app. Copy these files from the keys folder to the release keys folder that signs updates, and leave its sequence file alone: {}. Then publish a release, which takes installed apps to this root. Back up roots.json.",
            path.display(),
            files.join(", ")
        );
        if request.flag("new-root-key") {
            text.push_str(&format!(
                " Keep root.{version}.pk8 offline. It signs the next renewal."
            ));
        }
        if let Some(oldest) = done.oldest {
            text.push_str(&format!(
                " Apps with a root before {oldest} can no longer follow. Give them a new binary."
            ));
        }
        if let Some(last) = done.forgotten {
            text.push_str(&format!(
                " roots.json reached its size limit and no longer lists root {last} or any before it. They have run out, and no release leads on from them."
            ));
        }
        Ok(Outcome {
            result: json!({"bootstrap": path, "root_version": version, "release_files": files}),
            text,
            ..Outcome::default()
        })
    })
}

/// Warns about the newest roots of the releases just handled. After a renewal the delivery.json in
/// the app's source can hold a later one. A release that is not `signed` yet will use that root.
pub(super) fn root_warning(app: &Path, roots: &[String], signed: bool) -> Option<Diagnostic> {
    let parse = |text: &String| Some(exact_trust::parse_root(text.as_bytes()).ok()?.1);
    let source = app_root(app);
    let later = |root: &exact_trust::RootMetadata| {
        source.as_ref().filter(|(_, other)| {
            (&other.domain, &other.channel) == (&root.domain, &root.channel)
                && other.version > root.version
        })
    };
    if signed {
        for root in roots.iter().filter_map(parse) {
            if let Some((_, source)) = later(&root) {
                return Some(
                    Diagnostic::new(
                        ids::CHECK_WARNING,
                        format!("This release is signed under root {}, and the app's delivery.json has root {}. Sign the release again with the newest roots.json.", root.version, source.version),
                    )
                    .actual("delivery.json")
                    .fix(super::help::step("sign", "Review the signing inputs")),
                );
            }
        }
    }
    let (text, root) = roots
        .iter()
        .filter_map(|text| Some((text, parse(text)?)))
        .min_by_key(|(_, root)| root.expires_at)?;
    // Only a root that follows this one can replace it.
    let next = later(&root).filter(|(next, _)| signer::roots::Roots::follows(text, next));
    expiry_warning(next.map_or(&root, |(_, next)| next))
}

/// Warns of a root that has run out or has less than 30 days left.
pub(super) fn expiry_warning(root: &exact_trust::RootMetadata) -> Option<Diagnostic> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let notice = signer::roots::notice(root, now)?;
    Some(
        Diagnostic::new(ids::CHECK_WARNING, notice)
            .actual("delivery.json")
            .fix(super::help::step(
                "keys renew",
                "Show how to renew the root",
            )),
    )
}

/// The root in the delivery.json of the app's source.
fn app_root(app: &Path) -> Option<(String, exact_trust::RootMetadata)> {
    let bytes = std::fs::read(contract::delivery_file(app)).ok()?;
    let (app, root) = exact_delivery::DeliveryBootstrap::parse_for_launch(&bytes).ok()?;
    Some((app.root_text, root))
}

pub fn sign(request: &Request) -> Outcome {
    offline(request, |manifest, now| {
        let sequence = request.integer("sequence").unwrap() as u64;
        let root = signer::sign(
            &request.cwd.join(request.string("keys").unwrap()),
            &request.path("bootstrap").unwrap(),
            &request.cwd.join(manifest),
            request.string("sha256").unwrap(),
            sequence,
            request.string("commit").unwrap(),
            now,
        )?;
        let path = manifest.with_file_name("update.json");
        Ok(Outcome {
            result: json!({"update": path, "sequence": sequence}),
            text: format!("Signed sequence {sequence} in {}.", path.display()),
            findings: root_warning(&request.cwd, &[root], true)
                .into_iter()
                .collect(),
            ..Outcome::default()
        })
    })
}
