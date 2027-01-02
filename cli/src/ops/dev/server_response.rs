//! Response bodies for the local preview, including partial files and live reload.
use super::*;
use std::io::{Seek, SeekFrom};

// Ignore malformed and multipart ranges. An empty span is unsatisfiable.
fn byte_range(value: &str, size: u64) -> Option<std::ops::Range<u64>> {
    let (unit, bounds) = value.split_once('=')?;
    let (first, last) = bounds.split_once('-')?;
    if !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    // A decimal beyond u64 is past the end of any file.
    let number = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<u64>().unwrap_or(u64::MAX))
    };
    Some(match (first, last) {
        ("", "") => return None,
        ("", suffix) => size.saturating_sub(number(suffix)?)..size,
        (start, "") => number(start)?..size,
        (start, end) => number(start)?..size.min(number(end)?.saturating_add(1)),
    })
}

impl Request {
    pub(super) fn send(
        &self,
        stream: &mut TcpStream,
        ((tag, source), policy): (&(String, String), Option<&str>),
        status: u16,
        kind: &str,
        mut body: impl Read + Seek,
        size: u64,
    ) -> io::Result<()> {
        if kind == HTML {
            let mut headers = String::new();
            if let Some(policy) = policy {
                let hash = exact_static_web::chunk_api::inline_digest(source.as_bytes());
                let policy =
                    policy.replacen("script-src ", &format!("script-src 'sha256-{hash}' "), 1);
                if policy.contains(['\r', '\n']) {
                    return Err(io::Error::other("Invalid document policy"));
                }
                headers = format!("Content-Security-Policy: {policy}\r\n");
            }
            write_headers(stream, status, kind, size + tag.len() as u64, &headers)?;
            if !self.head {
                let mut page = Vec::new();
                body.take(size).read_to_end(&mut page)?;
                let (before, after) = page.split_at(page::place(&page));
                for part in [before, tag.as_bytes(), after] {
                    stream.write_all(part)?;
                }
            }
            return Ok(());
        }
        // Only language files survive a reload. Revalidate even when the editor
        // changed a different file, since a new build can change the keys in use.
        if status == 200
            && kind.starts_with("application/json")
            && self.target.starts_with("/exact-texts/")
            && self.range.is_none()
        {
            let mut words = Vec::new();
            body.take(size).read_to_end(&mut words)?;
            let tag = format!(r#""{}""#, exact_static_web::chunk_api::digest(&words));
            let same = self.if_none_match.as_ref().is_some_and(|header| {
                header
                    .split(',')
                    .map(str::trim)
                    .any(|s| s == "*" || s.trim_start_matches("W/") == tag)
            });
            if same {
                stream.write_all(b"HTTP/1.1 304 Not Modified\r\n")?;
            } else {
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n",
                    words.len()
                )?;
            }
            write!(
                stream,
                "Cache-Control: private, no-cache\r\nETag: {tag}\r\nConnection: close\r\n\r\n"
            )?;
            if !self.head && !same {
                stream.write_all(&words)?;
            }
            return Ok(());
        }
        let range = self
            .range
            .as_deref()
            .filter(|_| status == 200)
            .and_then(|v| byte_range(v, size));
        let accept = if status == 200 {
            "Accept-Ranges: bytes\r\n"
        } else {
            ""
        };
        let len = if let Some(span) = range {
            if span.is_empty() {
                let headers = format!("{accept}Content-Range: bytes */{size}\r\n");
                return write_headers(stream, 416, kind, 0, &headers);
            }
            let len = span.end - span.start;
            let headers = format!(
                "{accept}Content-Range: bytes {}-{}/{size}\r\n",
                span.start,
                span.end - 1
            );
            body.seek(SeekFrom::Start(span.start))?;
            write_headers(stream, 206, kind, len, &headers)?;
            len
        } else {
            write_headers(stream, status, kind, size, accept)?;
            size
        };
        if !self.head {
            io::copy(&mut body.take(len), stream)?;
        }
        Ok(())
    }
}
