//! Resolve a platform-specific window accent before checking token references.
//! The system branch leaves no override, just as if the role were undeclared.

use crate::{css, fold, Design, Diagnostic, Folded, Half, Value};

/// The fixed colours a design assigns to the accent role by host.
pub struct PlatformAccent {
    branches: Vec<(String, Option<Value>)>,
    fallback: Option<Value>,
    /// Source line of the role.
    pub line: u32,
    /// Source column of the role.
    pub col: u32,
}

impl PlatformAccent {
    /// Contrast under a white label and as text against the page, in every mode.
    pub fn contrast(
        &self,
        folding: &crate::Folding,
        host: &str,
    ) -> (Option<crate::AccentContrast>, Option<crate::AccentContrast>) {
        let Some(value) = self.colour(host) else {
            return (None, None);
        };
        (
            crate::white_over_values(&folding.design, std::slice::from_ref(value)),
            crate::text_over_page(folding, std::iter::repeat_n(value, folding.tuples)),
        )
    }

    /// None leaves the platform in charge of the accent.
    pub fn colour(&self, host: &str) -> Option<&Value> {
        self.branches
            .iter()
            .find(|(name, _)| name == host)
            .map_or(&self.fallback, |(_, value)| value)
            .as_ref()
    }
}

/// Select a fixed accent for a publication, keeping all branches for a check
/// that covers several hosts. A portable plan uses the fallback.
pub fn select_accent(
    design: &mut Design,
    host: &str,
) -> Result<Option<PlatformAccent>, Diagnostic> {
    let Some(index) = design
        .tokens
        .iter()
        .position(|t| t.name.value.eq_ignore_ascii_case("AccentColor"))
    else {
        return Ok(None);
    };
    let token = &design.tokens[index];
    let text = token.value.value.trim();
    let Some(mut args) = text
        .strip_prefix("-exact-platform-color(")
        .and_then(|s| s.strip_suffix(')'))
    else {
        return Ok(None);
    };
    if !crate::within_bounds(text) {
        return Ok(None);
    }
    let mut parts = Vec::new();
    while let Some((part, tail)) = crate::lex::split_top(args, ',') {
        parts.push(
            part.trim()
                .split_once(char::is_whitespace)
                .unwrap_or((part, "")),
        );
        args = tail;
    }
    // Ordinary platform paints still take SDK names and a fixed fallback.
    if args.trim() != "AccentColor" && !parts.iter().any(|(_, v)| v.trim() == "AccentColor") {
        return Ok(None);
    }
    let line = token.name.line;
    let col = token.name.col;
    let invalid = || {
        Diagnostic::new("forma-syntax",
        format!("`{text}`: give AccentColor one fixed colour, light-dark() pair or AccentColor per platform (ios, macos, web), then a fallback, without when lines"),
        line, col)
    };
    if design
        .tokens
        .iter()
        .skip(index + 1)
        .any(|t| t.name.value.eq_ignore_ascii_case("AccentColor"))
        || parts.is_empty()
        || !token.whens.is_empty()
        || token.kind.as_deref().is_some_and(|k| k != "color")
    {
        return Err(invalid());
    }
    let mut accent = PlatformAccent {
        branches: Vec::new(),
        fallback: literal(args.trim()).ok_or_else(invalid)?,
        line,
        col,
    };
    for (platform, value) in parts {
        if !matches!(platform, "ios" | "macos" | "web")
            || accent.branches.iter().any(|(p, _)| p == platform)
        {
            return Err(invalid());
        }
        accent
            .branches
            .push((platform.into(), literal(value.trim()).ok_or_else(invalid)?));
    }
    if let Some(colour) = accent.colour(host) {
        design.tokens[index].value.value = colour.css();
    } else {
        design.tokens.remove(index);
    }
    Ok(Some(accent))
}

fn literal(text: &str) -> Option<Option<Value>> {
    if text == "AccentColor" {
        return Some(None);
    }
    struct Literal;
    impl fold::Names for Literal {
        fn named(&mut self, _: &str) -> Result<fold::Named, fold::FoldError> {
            Ok(fold::Named::Unknown)
        }
    }
    let colour = fold::color(&css::parse(text).ok()?, &mut Literal).ok()?;
    match colour {
        Folded::One(Half::Legacy(..)) | Folded::Pair(Half::Legacy(..), Half::Legacy(..)) => {
            Some(Some(Value::Color(colour)))
        }
        _ => None,
    }
}
