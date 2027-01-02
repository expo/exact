//! The script of an open page of `exact dev`, and what the terminal says when a page cannot take
//! a save (LLP 1243.001 D7).
use std::io::{self, Read};

/// A fresh nonce for this response only. The update client checks the saved document's
/// script digests before lending its own nonce to the new boot.
fn nonce() -> io::Result<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use ring::rand::{SecureRandom, SystemRandom};

    let mut bytes = [0; 16];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| io::Error::other("Cannot generate a page nonce"))?;
    Ok(STANDARD.encode(bytes))
}

/// The tag and policy for a page of `revision`. A page older than the generation `since` reloads.
pub(super) fn script(
    revision: &str,
    since: u64,
    policy: Option<&str>,
    gallery: bool,
) -> io::Result<(String, String)> {
    let gallery = gallery && policy.is_some_and(|p| p.starts_with("script-src 'self' "));
    let extra = if gallery {
        include_str!("gallery.js")
    } else {
        "null"
    };
    let rules = serde_json::Value::from(policy)
        .to_string()
        .replace('<', "\\u003c");
    let script = include_str!("page.js")
        .replace("/*gallery*/", extra)
        .replace("/*policy*/", &rules);
    let lines = script
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("//"));
    let source = lines.collect::<Vec<_>>().join("\n");
    let mut attr = String::new();
    let mut headers = String::new();
    if let Some(policy) = policy {
        if policy.contains(['\r', '\n']) {
            return Err(io::Error::other("Invalid document policy"));
        }
        let grant = if gallery {
            let value = nonce()?;
            attr = format!(" nonce=\"{value}\"");
            format!("'nonce-{value}'")
        } else {
            let hash = exact_static_web::chunk_api::inline_digest(source.as_bytes());
            format!("'sha256-{hash}'")
        };
        let policy = policy.replacen("script-src ", &format!("script-src {grant} "), 1);
        headers = format!("Content-Security-Policy: {policy}\r\n");
    }
    Ok((
        format!("<script data-exact-dev=\"{revision} {since}\"{attr}>{source}</script>"),
        headers,
    ))
}

fn head(page: &[u8]) -> Option<usize> {
    page.windows(7).position(|w| w == b"</head>")
}

/// Reads `body` until the head has ended, or to its end if it has none.
pub(super) fn read_head(mut body: impl Read) -> io::Result<Vec<u8>> {
    let mut page = Vec::new();
    loop {
        let from = page.len().saturating_sub(6);
        let more = body.by_ref().take(1 << 16).read_to_end(&mut page)?;
        if more == 0 || head(&page[from..]).is_some() {
            return Ok(page);
        }
    }
}

/// Where the script goes: after everything else in the head, or last in a page without one.
pub(super) fn place(page: &[u8]) -> usize {
    head(page)
        .or_else(|| page.windows(7).rposition(|w| w == b"</body>"))
        .unwrap_or(page.len())
}

/// Why a page reloads. A page sends one of these names and never its own words.
pub(super) fn reason(name: &str) -> Option<&'static str> {
    Some(match name {
        "asked" => "it is older than the last full reload",
        "apart" => "it runs a canvas world or a release build, which hand over no state",
        "failed" => "the build failed",
        "head" => "a script in its head changed",
        "inline" => "its security policy admits only the scripts that it loaded with",
        "integrity" => "the browser could not verify the saved scripts",
        "module" => "it starts from a module script",
        "needs" => "a module, a grant or an origin changed",
        "policy" => "its security policy changed",
        "repair" => "it shows the error of a failed build",
        "script" => "the new page could not start",
        "turn" => "the new page refused the state",
        "refused" => "the new page is not available at its address",
        _ => return None,
    })
}

#[test]
fn only_the_start_of_a_page_is_read_to_find_its_head() {
    // The closing tag lies across the end of the first read.
    let (start, rest) = ("a".repeat((1 << 16) - 3), "b".repeat(1 << 20));
    let page = format!("{start}</head>{rest}");
    let read = read_head(page.as_bytes()).unwrap();
    assert_eq!((read.len(), place(&read)), (1 << 17, start.len()));
    assert_eq!(read_head(rest.as_bytes()).unwrap(), rest.as_bytes());
}
