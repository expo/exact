//! Resolve local image requests that the asset map did not rewrite.
use super::{local_asset, Plan};
use crate::{census::Census, diagnostic, routes::codec::pattern_literals};
use exact_route::canonical;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn unmapped(plan: &Plan, source: Option<&str>) -> Option<String> {
    let source = source?;
    let (name, _) = local_asset(source)?;
    if plan.facts.asset_urls.contains_key(name) {
        return None;
    }
    let mut path = canonical(source);
    if let Some(i) = path.find('?') {
        path.truncate(i);
    }
    path.starts_with("/assets/").then_some(path)
}

// The static host tries literal redirects by spelling before it decodes
// segments. Files then take precedence over capture patterns. Only redirects
// can supply a file through a route. A document shell returns HTML.
#[derive(Default)]
struct Redirects<'a> {
    literal: BTreeMap<String, String>,
    captures: Vec<Capture<'a>>,
}

struct Capture<'a> {
    shape: Vec<Option<String>>,
    source: &'a str,
    target: &'a str,
    mapping: &'a str,
}

impl<'a> Redirects<'a> {
    fn read(plan: &'a Plan) -> Self {
        let mut rules = Self::default();
        for row in &plan.redirects {
            let source = plan.str(row.from_pattern);
            let target = plan.str(plan.routes[row.to_route.0 as usize].pattern);
            let path = canonical(source);
            if path.contains("/:") {
                rules.captures.push(Capture {
                    shape: pattern_literals(&path),
                    source,
                    target,
                    mapping: plan.str(row.param_map),
                });
            } else {
                let target = canonical(target);
                if path != target {
                    rules.literal.insert(path, target);
                }
            }
        }
        rules
    }

    fn reaches_file(&self, plan: &Plan, path: &str, published: impl Fn(&str) -> bool) -> bool {
        let mut path = path.to_owned();
        // Fetch follows at most 20 redirects, including aliases made by URL normalization.
        for _ in 0..=20 {
            if let Some(target) = self.literal.get(&path) {
                path.clone_from(target);
                continue;
            }
            // Empty literal segments are significant in redirect sources.
            for part in path.split('/').filter(|part| part.contains('%')) {
                if exact_location::url::web_path_key(&format!("/{part}"), false).is_none() {
                    return false;
                }
            }
            let decoded = exact_location::decode_url(&path, false);
            if published(&decoded[1..]) {
                return true;
            }
            if self.captures.is_empty()
                || path.ends_with('/')
                || plan.route_pattern(&path).is_some()
            {
                return false;
            }
            let parts: Vec<_> = decoded.split('/').collect();
            let Some(rule) = self.captures.iter().find(|r| r.matches(&parts)) else {
                return false;
            };
            let Some(target) = rule.destination(&parts) else {
                return false;
            };
            path = target;
        }
        false
    }
}

impl Capture<'_> {
    fn matches(&self, parts: &[&str]) -> bool {
        self.shape.len() == parts.len()
            && self
                .shape
                .iter()
                .zip(parts)
                .all(|(literal, part)| literal.as_deref().map_or(!part.is_empty(), |s| s == *part))
    }

    // The host matches the canonical shape but maps names by their positions
    // in the declared pattern (web/serve/static-publication.mjs).
    fn destination(&self, parts: &[&str]) -> Option<String> {
        use std::fmt::Write;
        let mut path = String::new();
        for part in exact_location::parts(self.target) {
            path.push('/');
            let Some(name) = part.strip_prefix(':') else {
                path.push_str(part);
                continue;
            };
            let (_, from) = self
                .mapping
                .split(',')
                .filter_map(|pair| pair.split_once('='))
                .find(|(to, _)| *to == name)?;
            let index = self
                .source
                .split('/')
                .position(|s| s.strip_prefix(':') == Some(from))?;
            for b in parts.get(index)?.bytes() {
                if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                    path.push(b as char);
                } else {
                    write!(path, "%{b:02X}").unwrap();
                }
            }
        }
        Some(canonical(&path))
    }
}

pub(crate) fn check(
    plan: &Plan,
    routed: bool,
    files: &BTreeMap<String, Vec<u8>>,
    census: &mut Census,
) {
    // Snapshots and literal publications omit the plan's redirect rows.
    let redirects = if routed {
        Redirects::read(plan)
    } else {
        Redirects::default()
    };
    let assets: BTreeSet<_> = plan.facts.asset_urls.values().map(String::as_str).collect();
    let published = |name: &str| files.contains_key(name) || assets.contains(name);
    for (path, site) in std::mem::take(&mut census.unmapped_images) {
        if !redirects.reaches_file(plan, &path, published) {
            let finding = diagnostic::refusal(
                diagnostic::INPUT,
                format!("This image requests {path}, which does not resolve to a published file"),
                "Use a complete literal path for each local image. Choose among those paths with a conditional or a list.",
            );
            census.record_refusal(format!("node:{site}"), finding);
        }
    }
}
