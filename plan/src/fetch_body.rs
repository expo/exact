use super::*;

/// The server address `text` without a last slash, if a request can go to it: `https`, a host, an
/// optional port and path, and nothing else.
pub fn server_address(text: &str) -> Option<&str> {
    let text = text.strip_suffix('/').unwrap_or(text);
    let (authority, path) = {
        let rest = text.strip_prefix("https://")?;
        rest.split_at(rest.find('/').unwrap_or(rest.len()))
    };
    let (host, port) = match authority.strip_prefix('[') {
        Some(rest) => {
            let (host, port) = rest.split_once(']')?;
            (
                host,
                port.strip_prefix(':').or(port.is_empty().then_some("0"))?,
            )
        }
        None => authority.split_once(':').unwrap_or((authority, "0")),
    };
    let six = authority.starts_with('[');
    let named = |b: u8| match six {
        true => b.is_ascii_hexdigit() || matches!(b, b':' | b'.'),
        false => b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'),
    };
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-._~%!$&'()*+,;=:@".contains(&b);
    let segment = |s: &str| !matches!(s, "" | "." | "..") && s.bytes().all(plain);
    (!host.is_empty()
        && host.bytes().all(named)
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok()
        && (path.is_empty() || path[1..].split('/').all(segment)))
    .then_some(text)
}

/// Why a request with a wrong server address in parameter `name` is not sent.
pub fn not_a_server(name: &str) -> String {
    format!("`{name}` is not the address of a server, such as https://example.com")
}

impl Plan {
    /// What `origin` holds for a source whose argument names the server. It is also the grant.
    pub const ANY_HTTPS_ORIGIN: &'static str = "https:";

    /// The parameter of `row` that holds the address of its server, if the URL starts with one.
    pub fn fetch_server(&self, row: &FetchesRow) -> Option<&str> {
        let rest = self.str(row.url).strip_prefix('{')?;
        rest.split_once('}').map(|(name, _)| name)
    }

    /// The server of `row` as a message names it: its origin, or the parameter that holds it.
    pub fn fetch_place(&self, row: &FetchesRow) -> &str {
        self.fetch_server(row).unwrap_or(self.str(row.origin))
    }

    /// Whether a JSON body carries parameter `name` of `row`. One that only a
    /// header names, such as a login token, is sent in that header alone. The address of the
    /// server is not sent.
    pub fn fetch_body_carries(&self, row: &FetchesRow, name: &str) -> bool {
        let names = |template: &str| {
            template
                .split('{')
                .skip(1)
                .any(|part| part.split_once('}').is_some_and(|(found, _)| found == name))
        };
        self.fetch_server(row) != Some(name)
            && (self.str(row.body) != "json"
                || names(self.str(row.url))
                || !self.fetch_parts(row.headers).any(|(_, value)| names(value)))
    }
}
