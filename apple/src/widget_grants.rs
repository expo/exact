//! Grants for a standalone Mac widget, checked when packaged and before each refresh (LLP 1126.001 WP16).
use exact_js_ibex::{fetch_grants, secret_grants, socket_grants};

pub(super) fn check_module(ibc: &[u8]) -> Result<(), String> {
    let mut secrets = secret_grants(ibc).map_err(|e| e.to_string())?;
    let fetch = fetch_grants(ibc).map_err(|e| e.to_string())?;
    let sockets = socket_grants(ibc).map_err(|e| e.to_string())?;
    if !sockets.is_empty()
        || secrets
            .iter()
            .any(|line| line.split_whitespace().next() != Some("secret.keep"))
        || fetch
            .iter()
            .any(|line| line.split_whitespace().next() != Some("net.fetch"))
    {
        return Err("Use only secret.keep and net.fetch in a widget refresh.".into());
    }
    secrets.extend(fetch);
    check(&secrets.join("\n"))
}

pub(super) fn check(lines: &str) -> Result<(), String> {
    use exact_grants::{is_cloud_metadata, is_local_network, line_presence, Grant, GrantSet};
    let mut secret = false;
    let mut fetch = false;
    let allowed = "Declare only secret.keep names without a presence policy and net.fetch \
        grants for explicit, non-local HTTPS origins. A widget with requiresSecrets needs both.";
    if lines.lines().any(|line| line_presence(line).is_some()) {
        return Err(allowed.into());
    }
    for grant in GrantSet::parse(lines)
        .map_err(|why| format!("{why}. {allowed}"))?
        .iter()
    {
        match grant {
            Grant::SecretKeep(_) => secret = true,
            Grant::Fetch(origin)
                if origin.scheme == "https"
                    && !is_local_network(&origin.host, true)
                    && !is_cloud_metadata(&origin.host) =>
            {
                fetch = true
            }
            _ => return Err(allowed.into()),
        }
    }
    if !secret || !fetch {
        return Err(allowed.into());
    }
    Ok(())
}
