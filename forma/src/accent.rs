//! Resolve a platform-specific window accent before checking token references.
//! The system branch leaves no override, just as if the role were undeclared.

use crate::{css, fold, Design, Diagnostic, Folded, Half, Value};

/// The fixed colours a design assigns to the accent role by host.
pub struct PlatformAccent {
    branches: Vec<(String, Option<Value>)>,
    fallback: Option<Value>,
    omitted_pair: Option<Box<crate::Token>>,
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

    /// Check expressions without the override. When the selected host already
    /// uses the system role, check any omitted pair as a colour declaration.
    pub fn alternate_design(&self, design: &Design) -> Option<Design> {
        if let Some(token) = &self.omitted_pair {
            let mut other = design.clone();
            other.tokens.push((**token).clone());
            return Some(other);
        }
        let index = design
            .tokens
            .iter()
            .position(|t| t.name.value.eq_ignore_ascii_case("AccentColor"))?;
        let mut system = design.clone();
        without_override(&mut system, index);
        Some(system)
    }

    /// A fixed mark needs at least one custom colour and no change of scheme.
    pub fn can_mark_fixed(&self) -> bool {
        let mut values = self
            .branches
            .iter()
            .filter_map(|(_, v)| v.as_ref())
            .chain(&self.fallback)
            .peekable();
        values.peek().is_some()
            && values.all(|v| !crate::check::scheme_differs(std::slice::from_ref(v)))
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
    select_accent_for(design, |_| host)
}

/// Choose the branch to inspect after reading all of the platform colours.
pub fn select_accent_for<'a>(
    design: &mut Design,
    choose: impl FnOnce(&PlatformAccent) -> &'a str,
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
        .split_once('(')
        .filter(|(name, _)| name.eq_ignore_ascii_case("-exact-platform-color"))
        .map(|(_, args)| args)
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
    if !args.trim().eq_ignore_ascii_case("AccentColor")
        && !parts
            .iter()
            .any(|(_, v)| v.trim().eq_ignore_ascii_case("AccentColor"))
    {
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
        omitted_pair: None,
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
    let mut schemes = token.meta.iter().filter(|(key, _)| key == "scheme");
    if let Some((_, word)) = schemes.next() {
        if word != "fixed" || schemes.next().is_some() || !accent.can_mark_fixed() {
            return Err(Diagnostic::new("forma-scheme-fixed",
                "Use `scheme=fixed` once. It requires at least one custom accent and every custom colour must stay the same in light and dark. Otherwise remove the mark.",line,col));
        }
    }
    if let Some(colour) = accent.colour(choose(&accent)) {
        design.tokens[index].value.value = colour.css();
    } else {
        if token.meta.iter().any(|(key, _)| key == "pair") {
            // Only the kind and names matter here. A system colour has no
            // known contrast, so this fold contributes no warnings.
            let mut pair = token.clone();
            pair.value.value = "transparent".into();
            accent.omitted_pair = Some(Box::new(pair));
        }
        without_override(design, index);
    }
    Ok(Some(accent))
}

fn without_override(design: &mut Design, index: usize) {
    design.tokens.remove(index);
    if let Some(exports) = &mut design.exports {
        exports.retain(|e| !e.value.eq_ignore_ascii_case("AccentColor"));
    }
}

fn literal(text: &str) -> Option<Option<Value>> {
    if text.eq_ignore_ascii_case("AccentColor") {
        return Some(None);
    }
    struct Literal;
    impl fold::Names for Literal {
        fn named(&mut self, _: &str) -> Result<fold::Named, fold::FoldError> {
            Ok(fold::Named::Unknown)
        }
    }
    let colour = fold::color(&css::parse(text).ok()?, &mut Literal).ok()?;
    // Window tints and contrast checks consume the same eight-bit sRGB pair.
    let clip = |h: Half| Half::legacy(h.clipped());
    Some(Some(Value::Color(match colour {
        Folded::One(h) => Folded::One(clip(h)),
        Folded::Pair(l, d) => Folded::Pair(clip(l), clip(d)),
        Folded::Host(_) => return None,
    })))
}
