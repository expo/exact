//! Maven/Gradle coordinate validation, version ordering, and version-range matching (LLP 1279 D6).

use std::cmp::Ordering;

/// Rejects empty segments, path traversal (`..`, `.`), separators, colons, whitespace, and
/// control characters in any Maven coordinate field or cache path component.
pub(crate) fn validate_coord_segment(value: &str, label: &str) -> Result<(), String> {
    if value.is_empty()
        || value == "."
        || value == ".."
        || value.contains("..")
        || value.contains('/')
        || value.contains('\\')
        || value.contains(':')
        || value.bytes().any(|b| b <= 0x20 || b == 0x7f)
    {
        return Err(format!(
            "unsafe Maven {label} `{value}`: coordinate segments cannot contain path traversal, separators, or control characters."
        ));
    }
    Ok(())
}

/// Validates a dot-separated Maven groupId (each segment must be a safe path component).
pub(crate) fn validate_group(group: &str) -> Result<(), String> {
    if group.is_empty() {
        return Err("empty Maven groupId.".into());
    }
    for seg in group.split('.') {
        validate_coord_segment(seg, "groupId segment")?;
    }
    Ok(())
}

/// Validates a relative artifact filename or Gradle `.module` file URL (no `..`, no leading `/`,
/// no backslashes, no control chars).
pub(crate) fn validate_relative_path(raw: &str, label: &str) -> Result<(), String> {
    if raw.is_empty()
        || raw.starts_with('/')
        || raw.contains('\\')
        || raw.contains(':')
        || raw.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return Err(format!(
            "unsafe Maven {label} `{raw}`: path must be a safe relative path inside the repository."
        ));
    }
    for seg in raw.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(format!(
                "unsafe Maven {label} `{raw}`: path cannot contain `.` or `..` segments."
            ));
        }
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum VerToken {
    Num(u128),
    Qual(String),
}

fn qualifier_rank(q: &str) -> (i32, &str) {
    match q {
        "alpha" | "a" => (-5, ""),
        "beta" | "b" => (-4, ""),
        "milestone" | "m" => (-3, ""),
        "rc" | "cr" => (-2, ""),
        "snapshot" => (-1, ""),
        "" | "ga" | "final" | "release" => (0, ""),
        "sp" => (1, ""),
        other => (2, other),
    }
}

fn tokenize_version(v: &str) -> Vec<VerToken> {
    let mut tokens = Vec::new();
    let bytes = v.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if matches!(b, b'.' | b'-' | b'_' | b'+') {
            i += 1;
            continue;
        }
        if b.is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let num = v[start..i].parse::<u128>().unwrap_or(u128::MAX);
            tokens.push(VerToken::Num(num));
        } else {
            let start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_digit()
                && !matches!(bytes[i], b'.' | b'-' | b'_' | b'+')
            {
                i += 1;
            }
            tokens.push(VerToken::Qual(v[start..i].to_ascii_lowercase()));
        }
    }
    // Trim trailing canonical zeros and release/ga/final markers so `1.0.0 == 1.0 == 1.0-ga`.
    while let Some(last) = tokens.last() {
        match last {
            VerToken::Num(0) => {
                tokens.pop();
            }
            VerToken::Qual(q) if matches!(q.as_str(), "" | "ga" | "final" | "release") => {
                tokens.pop();
            }
            _ => break,
        }
    }
    tokens
}

/// Maven/Gradle version ordering where pre-release qualifiers (`alpha`, `beta`, `milestone`, `rc`,
/// `snapshot`) sort BEFORE the corresponding release (`1.0-alpha < 1.0-beta < 1.0-rc.1 < 1.0`),
/// numeric parts compare numerically (`1.0-alpha-2 < 1.0-alpha-10`), and trailing zero/release
/// markers normalize (`1.0.0 == 1.0`).
pub fn cmp_maven_version(a: &str, b: &str) -> Ordering {
    let ta = tokenize_version(a);
    let tb = tokenize_version(b);
    let len = ta.len().max(tb.len());
    for i in 0..len {
        let ord = match (ta.get(i), tb.get(i)) {
            (Some(VerToken::Num(x)), Some(VerToken::Num(y))) => x.cmp(y),
            (Some(VerToken::Qual(x)), Some(VerToken::Qual(y))) => {
                qualifier_rank(x).cmp(&qualifier_rank(y))
            }
            // A numeric component beats a qualifier at the same position (e.g. `1.0.1 > 1.0-alpha`,
            // `1.0.1 > 1.0-sp1` -> wait: `sp` > release, but `1.0.1` > `1.0-alpha`; in Maven
            // numeric > qualifier except when qualifier is post-release at end).
            (Some(VerToken::Num(_)), Some(VerToken::Qual(y))) => {
                if qualifier_rank(y).0 < 0 {
                    Ordering::Greater
                } else {
                    Ordering::Greater
                }
            }
            (Some(VerToken::Qual(x)), Some(VerToken::Num(_))) => {
                if qualifier_rank(x).0 < 0 {
                    Ordering::Less
                } else {
                    Ordering::Less
                }
            }
            (Some(VerToken::Num(x)), None) => x.cmp(&0),
            (None, Some(VerToken::Num(y))) => 0u128.cmp(y),
            (Some(VerToken::Qual(x)), None) => qualifier_rank(x).cmp(&(0, "")),
            (None, Some(VerToken::Qual(y))) => (0, "").cmp(&qualifier_rank(y)),
            (None, None) => Ordering::Equal,
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    Ordering::Equal
}

pub(crate) fn is_prerelease(v: &str) -> bool {
    tokenize_version(v)
        .iter()
        .any(|t| matches!(t, VerToken::Qual(q) if qualifier_rank(q).0 < 0))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VersionBound {
    pub(crate) version: String,
    pub(crate) inclusive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VersionInterval {
    pub(crate) lower: Option<VersionBound>,
    pub(crate) upper: Option<VersionBound>,
}

impl VersionInterval {
    fn contains(&self, candidate: &str) -> bool {
        if let Some(low) = &self.lower {
            let ord = cmp_maven_version(candidate, &low.version);
            if low.inclusive {
                if ord == Ordering::Less {
                    return false;
                }
            } else if ord != Ordering::Greater {
                return false;
            }
        }
        if let Some(high) = &self.upper {
            let ord = cmp_maven_version(candidate, &high.version);
            if high.inclusive {
                if ord == Ordering::Greater {
                    return false;
                }
            } else if ord != Ordering::Less {
                return false;
            }
        }
        true
    }
}

/// Parsed Maven/Gradle version requirement (exact version, bracket interval, or dynamic `+`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VersionReq {
    Exact(String),
    Ranges(Vec<VersionInterval>),
    DynamicPrefix(String),
}

impl VersionReq {
    pub(crate) fn parse(raw: &str) -> Result<Self, String> {
        let s = raw.trim();
        if s.is_empty() {
            return Err("empty Maven version requirement.".into());
        }
        // Maven range syntax starts with `[` or `(`.
        if s.starts_with('[') || s.starts_with('(') {
            let intervals = parse_intervals(s)?;
            // Single exact-pin interval `[1.2.3]` requires no metadata query.
            if intervals.len() == 1 {
                let iv = &intervals[0];
                if let (Some(l), Some(u)) = (&iv.lower, &iv.upper) {
                    if l.inclusive && u.inclusive && l.version == u.version {
                        return Ok(Self::Exact(l.version.clone()));
                    }
                }
            }
            return Ok(Self::Ranges(intervals));
        }
        // Gradle dynamic `+` suffix (e.g. `1.+`, `1.2.+`, `+`).
        if let Some(prefix) = s.strip_suffix('+') {
            let clean = prefix.trim_end_matches('.');
            if !clean.is_empty() {
                validate_coord_segment(clean, "version prefix")?;
            }
            return Ok(Self::DynamicPrefix(clean.to_owned()));
        }
        validate_coord_segment(s, "version")?;
        Ok(Self::Exact(s.to_owned()))
    }

    pub(crate) fn select_highest<'a>(&self, available: &'a [String]) -> Option<&'a str> {
        match self {
            Self::Exact(v) => available
                .iter()
                .find(|c| c.as_str() == v.as_str())
                .map(String::as_str),
            Self::Ranges(intervals) => {
                let wants_pre = intervals.iter().any(|iv| {
                    iv.lower.as_ref().is_some_and(|b| is_prerelease(&b.version))
                        || iv.upper.as_ref().is_some_and(|b| is_prerelease(&b.version))
                });
                let matching: Vec<&str> = available
                    .iter()
                    .map(String::as_str)
                    .filter(|c| intervals.iter().any(|iv| iv.contains(c)))
                    .collect();
                pick_best(&matching, wants_pre)
            }
            Self::DynamicPrefix(prefix) => {
                let matching: Vec<&str> = available
                    .iter()
                    .map(String::as_str)
                    .filter(|c| {
                        if prefix.is_empty() {
                            true
                        } else if let Some(rest) = c.strip_prefix(prefix.as_str()) {
                            rest.is_empty()
                                || rest.starts_with('.')
                                || rest.starts_with('-')
                                || rest.starts_with('_')
                        } else {
                            false
                        }
                    })
                    .collect();
                pick_best(&matching, false)
            }
        }
    }
}

fn pick_best<'a>(candidates: &[&'a str], allow_prerelease_over_stable: bool) -> Option<&'a str> {
    if candidates.is_empty() {
        return None;
    }
    if !allow_prerelease_over_stable {
        if let Some(best_stable) = candidates
            .iter()
            .copied()
            .filter(|c| !is_prerelease(c))
            .max_by(|a, b| cmp_maven_version(a, b))
        {
            return Some(best_stable);
        }
    }
    candidates
        .iter()
        .copied()
        .max_by(|a, b| cmp_maven_version(a, b))
}

fn parse_intervals(raw: &str) -> Result<Vec<VersionInterval>, String> {
    let mut intervals = Vec::new();
    let mut rest = raw.trim();
    while !rest.is_empty() {
        let lower_inc = match rest.as_bytes().first() {
            Some(b'[') => true,
            Some(b'(') => false,
            _ => {
                return Err(format!(
                    "invalid Maven version range `{raw}`: expected `[` or `(`."
                ))
            }
        };
        rest = &rest[1..];
        let close_pos = rest.find([']', ')']).ok_or_else(|| {
            format!("invalid Maven version range `{raw}`: missing closing bracket.")
        })?;
        let upper_inc = rest.as_bytes()[close_pos] == b']';
        let inside = &rest[..close_pos];
        rest = rest[close_pos + 1..].trim_start();
        if let Some(after_comma) = rest.strip_prefix(',') {
            rest = after_comma.trim_start();
            if rest.is_empty() {
                return Err(format!(
                    "invalid Maven version range `{raw}`: trailing comma."
                ));
            }
        } else if !rest.is_empty() {
            return Err(format!(
                "invalid Maven version range `{raw}`: unexpected text `{rest}`."
            ));
        }

        let (lower, upper) = if let Some((l_raw, u_raw)) = inside.split_once(',') {
            if u_raw.contains(',') {
                return Err(format!(
                    "invalid Maven version range `{raw}`: too many commas in interval."
                ));
            }
            let l = l_raw.trim();
            let u = u_raw.trim();
            let lower = if l.is_empty() {
                None
            } else {
                validate_coord_segment(l, "version range bound")?;
                Some(VersionBound {
                    version: l.to_owned(),
                    inclusive: lower_inc,
                })
            };
            let upper = if u.is_empty() {
                None
            } else {
                validate_coord_segment(u, "version range bound")?;
                Some(VersionBound {
                    version: u.to_owned(),
                    inclusive: upper_inc,
                })
            };
            if lower.is_none() && upper.is_none() {
                return Err(format!(
                    "invalid Maven version range `{raw}`: unbounded empty interval."
                ));
            }
            (lower, upper)
        } else {
            let v = inside.trim();
            if v.is_empty() || !lower_inc || !upper_inc {
                return Err(format!(
                    "invalid Maven version range `{raw}`: single version must use `[version]`."
                ));
            }
            validate_coord_segment(v, "version")?;
            (
                Some(VersionBound {
                    version: v.to_owned(),
                    inclusive: true,
                }),
                Some(VersionBound {
                    version: v.to_owned(),
                    inclusive: true,
                }),
            )
        };
        intervals.push(VersionInterval { lower, upper });
    }
    if intervals.is_empty() {
        return Err(format!("invalid Maven version range `{raw}`."));
    }
    Ok(intervals)
}

/// Parses `<versioning><versions><version>...</version></versions></versioning>` from a Maven
/// `maven-metadata.xml` file, ignoring malformed or unsafe version strings.
pub(crate) fn parse_maven_metadata_versions(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(versions_start) = xml.find("<versions>") else {
        return out;
    };
    let rest = &xml[versions_start + "<versions>".len()..];
    let body = match rest.find("</versions>") {
        Some(end) => &rest[..end],
        None => rest,
    };
    let mut scan = body;
    while let Some(open) = scan.find("<version>") {
        scan = &scan[open + "<version>".len()..];
        let Some(close) = scan.find("</version>") else {
            break;
        };
        let v = scan[..close].trim();
        if validate_coord_segment(v, "metadata version").is_ok() {
            out.push(v.to_owned());
        }
        scan = &scan[close + "</version>".len()..];
    }
    out
}
