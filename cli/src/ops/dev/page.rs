//! The script of an open page of `exact dev`, and what the terminal says when a page cannot take
//! a save (LLP 1243.001 D7).
use std::io::{self, Read};

/// The document policy without the digests of its inline scripts, which change with every page.
fn rule(policy: &str) -> String {
    let words = policy.split(' ').filter(|w| !w.starts_with("'sha256-"));
    words.collect::<Vec<_>>().join(" ")
}

/// The tag for a page of `revision`. A page older than the generation `since` reloads.
pub(super) fn script(revision: &str, since: u64, policy: Option<&str>) -> (String, String) {
    let lines = include_str!("page.js").lines().map(str::trim);
    let lines: Vec<_> = lines.filter(|line| !line.starts_with("//")).collect();
    let policy = serde_json::Value::from(policy.map(rule)).to_string();
    let lines = lines.join("\n");
    let source = lines.replace("/*policy*/", &policy.replace('<', "\\u003c"));
    (
        format!("<script data-exact-dev=\"{revision} {since}\">{source}</script>"),
        source,
    )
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
