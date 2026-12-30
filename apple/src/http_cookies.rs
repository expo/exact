//! Splits comma-joined `Set-Cookie` values from Apple's `HTTPURLResponse.allHeaderFields`.
//! Shared by `url_session` (`app.ts`) and `library_http` (compiled app code) (P11).

/// `HTTPURLResponse` joins repeated `Set-Cookie` fields with commas. A comma separates two
/// cookies when a name and `=` follow it. The comma of an `Expires` date has a day after it.
pub(crate) fn split_cookies(joined: &str) -> impl Iterator<Item = &str> {
    let starts_cookie = |text: &str| {
        let text = text.trim_start();
        text.find([',', ';', '=']).is_some_and(|end| {
            end > 0 && text[end..].starts_with('=') && !text[..end].contains(char::is_whitespace)
        })
    };
    let mut rest = Some(joined);
    std::iter::from_fn(move || {
        let text = rest?;
        let comma = text
            .match_indices(',')
            .find(|(at, _)| starts_cookie(&text[at + 1..]));
        rest = comma.map(|(at, _)| text[at + 1..].trim_start());
        Some(comma.map_or(text, |(at, _)| &text[..at]))
    })
}
