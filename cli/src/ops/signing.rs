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
        let shown = |path: &Path| {
            let path = path.strip_prefix(request.cwd.join(dir)).unwrap_or(path);
            dir.join(path).display().to_string()
        };
        let files: Vec<_> = done.release_files.iter().map(|path| shown(path)).collect();
        let path = dir.join("delivery.json");
        let mut text = format!(
            "Root {version} is valid for 90 days. Copy {} into the app. Copy {} to the release keys folder that signs updates, and leave its sequence file alone. Then publish a release, which takes installed apps to this root. Back up {}.",
            path.display(),
            files.join(", "),
            dir.join("roots.json").display()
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
        Ok(Outcome {
            result: json!({"bootstrap": path, "root_version": version, "release_files": files}),
            text,
            ..Outcome::default()
        })
    })
}

/// The warning of a check, which knows only the roots it read. After a renewal the app's own
/// delivery.json can hold a later one. A release that is not `signed` yet will use that root.
pub(super) fn root_warning(
    app: &Path,
    root: &exact_trust::RootMetadata,
    signed: bool,
) -> Option<Diagnostic> {
    let source = app_root(app).filter(|other| {
        (&other.domain, &other.channel) == (&root.domain, &root.channel)
            && other.version > root.version
    });
    let Some(source) = source else {
        return expiry_warning(root);
    };
    if !signed {
        return expiry_warning(&source);
    }
    let mut warning = expiry_warning(root)?;
    warning.message = format!(
        "This release is signed under root {}, which has less than 30 days left. The app's delivery.json has root {}. Sign the release again with the newest roots.json.",
        root.version, source.version
    );
    Some(warning)
}

/// Warns of a root that has run out or has less than 30 days left.
fn expiry_warning(root: &exact_trust::RootMetadata) -> Option<Diagnostic> {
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
fn app_root(app: &Path) -> Option<exact_trust::RootMetadata> {
    let bytes = std::fs::read(contract::delivery_file(app)).ok()?;
    let (_, root) = exact_delivery::DeliveryBootstrap::parse_for_launch(&bytes).ok()?;
    Some(root)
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
            findings: expiry_warning(&root).into_iter().collect(),
            ..Outcome::default()
        })
    })
}
