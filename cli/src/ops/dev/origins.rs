//! The public addresses of the editor and its previews (LLP 1199 D4).

use std::{collections::BTreeSet, net::SocketAddr};

// Both origins can appear as single sources in a document policy.
fn web_origin(url: &url::Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some_and(|host| {
            host.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b))
        })
}

pub(super) fn address_variable(name: &str) -> Result<Option<String>, String> {
    match std::env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => Err(format!(
            "Set {name} to a UTF-8 URL or unset it to use loopback."
        )),
    }
}

pub(super) fn preview_origin_for(
    public_url: &str,
    value: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let origin = url::Url::parse(value)
        .ok()
        .filter(web_origin)
        .map(|url| (url.origin().ascii_serialization(), url))
        .filter(|(origin, url)| {
            url.as_str().strip_suffix('/') == Some(origin) && !value.chars().any(char::is_control)
        })
        .map(|(origin, _)| origin)
        .ok_or("Set EXACT_DEV_PREVIEW_URL to an HTTP or HTTPS origin, such as https://stories.example.com, or unset it.")?;
    let page = url::Url::parse(public_url).map(|url| url.origin().ascii_serialization());
    if page.is_ok_and(|page| page == origin) {
        return Err("Set EXACT_DEV_PREVIEW_URL to an origin other than the page's.".into());
    }
    Ok(Some(origin))
}

pub(super) fn public_url_for(port: u16, override_url: Option<&str>) -> Result<String, String> {
    let Some(value) = override_url.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(format!("http://127.0.0.1:{port}/"));
    };
    url::Url::parse(value)
        .ok()
        .filter(|url| {
            matches!(url.scheme(), "http" | "https") && !value.chars().any(char::is_control)
        })
        .map(String::from)
        .ok_or_else(|| {
            "Set EXACT_DEV_PUBLIC_URL to an HTTP or HTTPS URL, or unset it to use loopback.".into()
        })
}

pub(super) fn lan_hosts() -> Result<BTreeSet<String>, String> {
    let interfaces = if_addrs::get_if_addrs()
        .map_err(|e| format!("cannot list LAN addresses: {e}. Retry without --lan."))?;
    Ok(interfaces
        .into_iter()
        .map(|interface| interface.ip())
        .filter(|ip| super::lan_ip(*ip))
        .map(|ip| ip.to_string())
        .collect())
}

/// A proxy can rewrite Host. Choose the parents once, before serving any frames.
pub(super) fn editor_origins(bound: SocketAddr, public_url: &str) -> Result<String, String> {
    let public = url::Url::parse(public_url)
        .ok()
        .filter(web_origin)
        .ok_or("For separate previews, set EXACT_DEV_PUBLIC_URL to a URL with a hostname that a frame policy can name, such as https://gallery.example.")?;
    let mut hosts = vec!["localhost".to_owned(), "127.0.0.1".to_owned()];
    if bound.ip().is_unspecified() {
        hosts.extend(lan_hosts()?);
    }
    let port = match bound.port() {
        80 => String::new(),
        port => format!(":{port}"),
    };
    let mut origins: Vec<_> = hosts
        .into_iter()
        .map(|host| format!("http://{host}{port}"))
        .collect();
    let public = public.origin().ascii_serialization();
    if !origins.contains(&public) {
        origins.push(public);
    }
    Ok(origins.join(" "))
}
