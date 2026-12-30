//! The data formats exchanged with other Windows apps (LLP 1271.008 D12).

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn only_a_read_reports_permission_denied_without_a_window() {
        assert_eq!(no_window("readText"), "PermissionDenied: No app window");
        assert_eq!(no_window("readImage"), "PermissionDenied: No app window");
        assert_eq!(no_window("writeImage"), "No app window");
    }

    #[test]
    fn a_late_owner_cannot_deliver_text_or_start_another_read() {
        let (release, owner) = std::sync::mpsc::channel();
        let mut reader = Reader::default();
        let result = reader.within(Duration::ZERO, move || {
            owner.recv_timeout(Duration::from_secs(5)).unwrap();
            Ok("tea")
        });
        let retry = reader.within(Duration::from_secs(5), || Ok(()));
        release.send(()).unwrap();
        reader.pending.take().unwrap().join().unwrap();
        assert_eq!(retry, Err(UNAVAILABLE));
        assert_eq!(result, Err("UNAVAILABLE"));
        assert_eq!(
            reader.within(Duration::from_secs(5), || Ok("tea")),
            Ok("tea")
        );
    }

    #[test]
    fn fragment_offsets_count_utf8_bytes() {
        let fragment = "<b>Thé 🍵</b>";
        let data = html_format(fragment);
        let offset = |key: &str| -> usize {
            data.lines()
                .find_map(|line| line.strip_prefix(key))
                .unwrap()
                .parse()
                .unwrap()
        };
        let body = &data[offset("StartHTML:")..offset("EndHTML:")];
        assert!(body.starts_with("<html>") && body.ends_with("</html>"));
        assert_eq!(
            &data[offset("StartFragment:")..offset("EndFragment:")],
            fragment
        );
        assert_eq!(&data[offset("EndHTML:")..], "\0");
    }

    #[test]
    fn paste_requires_terminated_utf16_and_counts_utf8_bytes() {
        assert_eq!(decode(&[0xd800, 0], true, 4), Err("INVALID_TEXT"));
        assert_eq!(decode(&[0xdc00, 0], true, 4), Err("INVALID_TEXT"));
        assert_eq!(decode(&[65], true, 4), Err("INVALID_TEXT"));
        let units = "🍵\r\n\0padding".encode_utf16().collect::<Vec<_>>();
        assert_eq!(decode(&units, true, 5).unwrap(), "🍵\n");
        assert_eq!(decode(&units, true, 4), Err("PAYLOAD_TOO_LARGE"));
        assert_eq!(decode(&units, false, 4).unwrap(), "🍵");
    }
}

#[cfg(any(feature = "clipboard-paste", test))]
pub(crate) fn decode(data: &[u16], multiline: bool, limit: usize) -> Result<String, &'static str> {
    let mut text = String::new();
    let mut cr = false;
    for ch in char::decode_utf16(data.iter().copied()) {
        let ch = ch.map_err(|_| "INVALID_TEXT")?;
        match ch {
            '\0' => return Ok(text),
            '\r' | '\n' => {
                if multiline && !(cr && ch == '\n') {
                    text.push('\n');
                }
            }
            _ => text.push(ch),
        }
        if text.len() > limit {
            return Err("PAYLOAD_TOO_LARGE");
        }
        cr = ch == '\r';
    }
    Err("INVALID_TEXT")
}

#[cfg(any(feature = "clipboard-rich", test))]
pub(crate) fn html_format(fragment: &str) -> String {
    const BEFORE: &str = "<html><body><!--StartFragment-->";
    const AFTER: &str = "<!--EndFragment--></body></html>";
    let header = |start: usize| {
        let first = start + BEFORE.len();
        let last = first + fragment.len();
        let end = last + AFTER.len();
        format!("Version:1.0\r\nStartHTML:{start:010}\r\nEndHTML:{end:010}\r\nStartFragment:{first:010}\r\nEndFragment:{last:010}\r\n")
    };
    let header = header(header(0).len());
    format!("{header}{BEFORE}{fragment}{AFTER}\0")
}

#[cfg(any(
    test,
    feature = "clipboard-read-image",
    feature = "clipboard-read-text"
))]
mod delayed {
    use std::time::Duration;
    pub(crate) const UNAVAILABLE: &str = "UNAVAILABLE";

    pub(crate) fn no_window(operation: &str) -> &'static str {
        use exact_core_plan::clipboard_identity::{READ_IMAGE, READ_TEXT};
        if matches!(operation, READ_IMAGE | READ_TEXT) {
            "PermissionDenied: No app window"
        } else {
            "No app window"
        }
    }

    /// A delayed owner can hold the clipboard beyond the caller's deadline.
    #[derive(Default)]
    pub(crate) struct Reader {
        pub(super) pending: Option<std::thread::JoinHandle<()>>,
    }

    impl Reader {
        pub(crate) fn within<T: Send + 'static>(
            &mut self,
            wait: Duration,
            read: impl FnOnce() -> Result<T, &'static str> + Send + 'static,
        ) -> Result<T, &'static str> {
            if self
                .pending
                .as_ref()
                .is_some_and(|thread| !thread.is_finished())
            {
                return Err(UNAVAILABLE);
            }
            self.pending = None;
            let (send, receive) = std::sync::mpsc::channel();
            let thread = std::thread::Builder::new()
                .spawn(move || {
                    let _ = send.send(read());
                })
                .map_err(|_| UNAVAILABLE)?;
            receive.recv_timeout(wait).map_err(|_| {
                self.pending = Some(thread);
                UNAVAILABLE
            })?
        }
    }
}
#[cfg(any(
    test,
    feature = "clipboard-read-image",
    feature = "clipboard-read-text"
))]
pub(crate) use delayed::*;
