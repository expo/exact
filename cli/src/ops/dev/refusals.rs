//! What `exact dev` prints when a host refuses an app or its build.

use super::refused;
use exact_diag::{ids, Diagnostic};
use exact_macos::build::BuildError;
use exact_op::Request;
use serde_json::Value;
use std::path::Path;

/// Name the shapes that no longer fit the app's backend, as `exact check` does.
pub(super) fn explain_shapes(app: &Path, host: &str, findings: &mut Vec<Diagnostic>) {
    crate::ops::check::shapes::explain(app, &app.join("app.contract"), Some(host), findings);
}

pub(super) fn report_ios_error(request: &Request, error: exact_apple_tool::Failure) {
    use exact_apple_tool::Failure::{Admission, DevelopmentHost, Internal, ResidentSwift};
    if matches!(
        error,
        Admission(_) | DevelopmentHost(_) | ResidentSwift { .. } | Internal(_)
    ) || crate::ops::check::shapes::refuses_types(&error.to_string())
    {
        for refusal in ios_refusals(request, error) {
            eprint!("{}", exact_diag::render(&refusal));
        }
    } else {
        eprintln!("exact dev (iOS): {error}");
    }
}

/// For an app that the target cannot run, give the findings of `exact check ios`. They name the
/// line and the repair. The host knows only that it cannot run the app.
pub(super) fn ios_refusals(request: &Request, error: exact_apple_tool::Failure) -> Vec<Diagnostic> {
    let app = &request.cwd;
    if let exact_apple_tool::Failure::Internal(log) = &error {
        if let Some(d) = crate::module_error(app, log, &request.argv) {
            return vec![d];
        }
    }
    use exact_apple_tool::Failure::{DevelopmentHost, Environment, ResidentSwift, Usage};
    if matches!(error, Environment(_) | ResidentSwift { .. } | Usage(..)) {
        return vec![launch_refusal(app, error)];
    }
    if request.host == Some("ios") && request.string("preview").is_some() {
        let mut found = match error {
            exact_apple_tool::Failure::Admission(findings) | DevelopmentHost(findings) => findings,
            error => vec![launch_refusal(app, error)],
        };
        explain_shapes(app, "ios", &mut found);
        return found;
    }
    let argv = ["check", "ios"].map(String::from);
    let mut found = crate::parse::parse(&crate::grammar(), &argv, app)
        .map(|(op, request)| (op.handler)(&request).findings)
        .unwrap_or_default();
    found.retain(|finding| finding.severity == exact_diag::Severity::Error);
    if found.is_empty() {
        found = match error {
            DevelopmentHost(named) => named,
            error => vec![launch_refusal(app, error)],
        };
    }
    found
}

pub(super) fn report_macos_error(request: &Request, error: BuildError) {
    if matches!(
        error,
        BuildError::Source(_)
            | BuildError::Presentation(_)
            | BuildError::Tool(_)
            | BuildError::GroupIdentity(_)
            | BuildError::GroupProfile(_)
            | BuildError::ExternalSigning
    ) {
        for refusal in macos_refusals(request, error) {
            eprint!("{}", exact_diag::render(&refusal));
        }
    } else {
        eprintln!("exact dev (macOS): {error}");
    }
}

pub(super) fn macos_refusals(request: &Request, error: BuildError) -> Vec<Diagnostic> {
    let mut found = match error {
        BuildError::Source(findings) => findings,
        error @ (BuildError::Presentation(_)
        | BuildError::GroupProfile(_)
        | BuildError::GroupIdentity(_)
        | BuildError::ExternalSigning) => {
            crate::ops::release::macos_refusal(request, true, error).findings
        }
        BuildError::Tool(log) => {
            vec![crate::module_error(&request.cwd, &log, &request.argv)
                .unwrap_or_else(|| refused(log, None))]
        }
        error => vec![refused(error.to_string(), None)],
    };
    explain_shapes(&request.cwd, "macos", &mut found);
    found
}

const SIMULATOR_BUILD: &str = "exact build ios --sdk simulator --profile direct";

/// Why no prebuilt host of `exact dev ios` runs an app with its own module, by the plan of its
/// build, and the first setting to blame. The check names the `styles` with their lines, in
/// warnings of their own. Otherwise, whether that build links from source and takes no host pack.
pub(in crate::ops) fn module_refusal(
    app: &Path,
    styles: bool,
) -> Result<bool, (String, Option<String>)> {
    use exact_apple_stamp::classify::{module_supplies, NativeReason};
    let argv = SIMULATOR_BUILD.split(' ').skip(1).chain(["--plan"]);
    let argv: Vec<_> = argv.map(String::from).collect();
    // An app can select the same provider and lose its link by adding a video.
    let plan = crate::parse::parse(&crate::grammar(), &argv, app)
        .ok()
        .filter(|(_, request)| request.flag("plan"))
        .map(|(op, request)| (op.handler)(&request).result)
        .unwrap_or(Value::Null);
    let standalone = plan["state"] == "prepared";
    if plan["module_link"] == true || standalone {
        return Ok(standalone);
    }
    let mut blockers: Vec<NativeReason> =
        serde_json::from_value(plan["native_reasons"].clone()).unwrap_or_default();
    blockers.retain(|r| !module_supplies(r, true, true));
    let count = blockers.len();
    blockers.retain(|r| styles || r.kind != "uikit_style_unsupported");
    if blockers.is_empty() && count > 0 {
        return Ok(false);
    }
    let mut message = String::from(
        "The prebuilt hosts of `exact dev ios` cannot run this app with its own module.",
    );
    if blockers.is_empty() {
        message.push_str(" The module SDK lacks its audio, another package or a part of its page.");
    }
    for reason in &blockers {
        message.push_str(&format!(" {}.", reason.detail.trim_end_matches('.')));
    }
    Err((message, blockers.into_iter().find_map(|r| r.key)))
}

fn launch_refusal(app: &Path, error: exact_apple_tool::Failure) -> Diagnostic {
    use exact_diag::{Applicability, Fix};
    let exact_apple_tool::Failure::ResidentSwift {
        provider,
        bundle,
        identifier,
    } = error
    else {
        return refused(error.to_string(), None);
    };
    let lost = "The development launcher did not complete.";
    let standalone = match module_refusal(app, true) {
        Ok(standalone) => standalone,
        Err((message, setting)) => {
            return Diagnostic::new(ids::DEV_REFUSED, message)
                .actual(setting.unwrap_or(provider))
                .lost(lost)
                .fix(Fix::command(
                    "Check the standalone simulator build",
                    Applicability::None,
                    SIMULATOR_BUILD.split(' ').chain(["--plan", "--json"]),
                ));
        }
    };
    let output = format!(
        ".exact/build/{}/simulator/{bundle}",
        contract::for_variant("ios")
    );
    let mut guidance = String::from(
        "The prebuilt iOS development host cannot load this provider. With Xcode and one booted simulator, run these commands in order from the app directory.",
    );
    if !standalone && std::env::var_os("EXACT_TOOLCHAIN_ROOT").is_none() {
        guidance.push_str(
            " For a source checkout, add `--host-pack <simulator-pack-directory>` to the build command.",
        );
    }
    let command =
        |title, argv: &[&str]| Fix::command(title, Applicability::None, argv.iter().copied());
    let build: Vec<_> = SIMULATOR_BUILD.split(' ').collect();
    Diagnostic::new(ids::DEV_REFUSED, guidance)
        .actual(provider)
        .lost(lost)
        .fix(command("Build the standalone app", &build))
        .fix(command(
            "Install the app",
            &["xcrun", "simctl", "install", "booted", &output],
        ))
        .fix(command(
            "Launch the app",
            &["xcrun", "simctl", "launch", "booted", &identifier],
        ))
}
