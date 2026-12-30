//! Standalone products link the selected source into a private archive.
use super::{app_bytecode, publication, BuildAction, Failure, Options, Product};
use crate::sign::Extensions;
use exact_apple_stamp::{plist::Entitlements, stamp::SignBundle, SdkTarget, StampError};
use exact_op::{Outcome, Request};
use serde_json::json;
use std::path::{Path, PathBuf};

pub fn check(plan: &exact_plan::Plan, map: &contract::SourceMap) -> Result<(), String> {
    check_module(plan, map, false)
}

pub fn check_module(
    plan: &exact_plan::Plan,
    map: &contract::SourceMap,
    release: bool,
) -> Result<(), String> {
    app_bytecode::resolve(map.compiled_app_root(), plan, map, !release, false).map(drop)
}

/// Link the app of `exact dev ios` that no prebuilt host runs. The next build in `out` keeps the
/// executable while nothing that the link reads changes.
pub fn link_interactive(app: &Path, out: &Path) -> super::Result<Product> {
    if !out.exists() {
        crate::first_build();
    }
    let action = BuildAction::LinkPath {
        core: true,
        out: Some(out),
    };
    Options::development(true).link_standalone("actor", &app.join("app.contract"), action)
}

pub fn has_widget_bundle(manifest: &contract::Manifest) -> bool {
    [
        "/widgets/0",
        "/live_activities/0",
        "/controls/0",
        "/host/ios/widgetBundle",
    ]
    .iter()
    .any(|key| manifest.json.pointer(key).is_some())
}

pub(super) type Prepare<'a> =
    dyn Fn(&Entitlements, Extensions) -> super::Result<Box<SignBundle>> + 'a;

pub(super) fn signing_error(error: StampError) -> Failure {
    use exact_diag::{ids, Applicability, Diagnostic, Fix};
    let unsigned = ["exact", "build", "ios", "--sdk", "device", "--unsigned"];
    Failure::Admission(vec![Diagnostic::new(
        ids::BUILD_SIGNING_UNAVAILABLE,
        error.to_string(),
    )
    .lost("No iOS app bundle was produced.")
    .fix(Fix::command(
        "Build for external signing",
        Applicability::PossiblyWrong,
        unsigned,
    ))])
}

pub fn link(
    request: &Request,
    prepare: impl Fn(&Path, &Entitlements, Extensions) -> Result<Box<SignBundle>, StampError>,
) -> super::Result<Outcome> {
    let (sdk, mut outcome) =
        exact_apple_stamp::classify::standalone_plan(request).map_err(Failure::check)?;
    return_if!(request.flag("plan") => Ok(outcome));
    let simulator = sdk == SdkTarget::Simulator;
    let signing = request.string("sign-identity").is_some();
    let destination = if signing {
        "device-signed"
    } else {
        sdk.as_str()
    };
    let out = request
        .string("out")
        .map(|p| request.cwd.join(p))
        .unwrap_or_else(|| request.cwd.join(".exact/build/ios").join(destination));
    let options = if request.flag("release") {
        Options::release(simulator)
    } else {
        Options::development(simulator)
    };
    let source = request.cwd.join("app.contract");
    let bundle = if signing {
        let signer =
            |app: &Entitlements, extensions| prepare(&out, app, extensions).map_err(signing_error);
        signed_product(options, &source, &out, &signer)?
    } else {
        let action = BuildAction::LinkPath {
            core: true,
            out: Some(&out),
        };
        let product = options.link_standalone("actor", &source, action)?;
        if !simulator {
            publication::signing_artifacts(&mut outcome, &product)?;
        }
        product.bundle
    };
    outcome.result["bundle"] = json!(bundle);
    outcome.result["signed"] = json!(simulator || signing);
    outcome.text = format!("Linked {}", bundle.display());
    Ok(outcome)
}

/// Keep all intermediates private. Publish only the verified bundle and its final byte counts.
fn signed_product(
    options: Options,
    source: &Path,
    out: &Path,
    prepare: &Prepare<'_>,
) -> super::Result<PathBuf> {
    let parent = out
        .parent()
        .ok_or_else(|| Failure::check("Choose an output directory."))?;
    std::fs::create_dir_all(parent)?;
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let stage = builder.prefix(".exact-ios-stage-").tempdir_in(parent)?;
    let action = BuildAction::SignPath {
        out: stage.path(),
        prepare,
    };
    let mut signed = options.link_standalone("actor", source, action)?;
    let bundle = signed.bundle;
    signed.bundle = out.join(bundle.file_name().unwrap());
    signed.executable = signed.bundle.join(signed.executable.file_name().unwrap());
    let record = stage.path().join("product.json");
    let mut receipt = json!(signed);
    receipt["signed"] = true.into();
    receipt["distributable"] = false.into();
    publication::write_pretty(&record, &receipt)?;
    reject_if!(out.is_symlink() => Failure::check("Choose an output directory without a symbolic link."));
    let _lock = publication::Output::claim(out)?;
    let previous = signed.bundle.join("embedded.mobileprovision").is_file();
    for entry in std::fs::read_dir(out)? {
        let path = entry?.path();
        if !previous || (path != out.join("product.json") && path != signed.bundle) {
            return Err(Failure::check(
                "Choose an empty --out or the previous signed build of this app.",
            ));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(out, std::fs::Permissions::from_mode(0o700))?;
    }
    exact_native_cache::publish(stage, &[(&bundle, out), (&record, out)], None, |_| Ok(()))?;
    Ok(signed.bundle)
}
