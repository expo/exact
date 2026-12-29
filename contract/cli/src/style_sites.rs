//! Style locations share the plan-bound development table (LLP 1172.020 E10).
use super::{Origin, SourceMap};
use contract_syntax::Span;
use exact_kernel_style::StyleId;
use std::collections::HashMap;

pub(super) struct SiteDesign {
    pub folded: exact_forma::Folding,
    // The app starts at zero. Each package occupies its own band (LLP 1121 D11).
    bands: Vec<(u32, usize)>,
}

impl SiteDesign {
    pub(super) fn location(&self, line: u32) -> Result<(usize, u32), String> {
        let &(base, source) = self
            .bands
            .iter()
            .rev()
            .find(|(base, _)| *base <= line)
            .ok_or("missing design source")?;
        Ok((source, line - base))
    }
}

impl SourceMap {
    pub(super) fn site_design(&self, trace: bool) -> Result<Option<SiteDesign>, String> {
        let mut app = None;
        let mut packages = vec![];
        let mut bands = vec![];
        for (source, (path, text)) in self.compiled_sources().enumerate() {
            if Some(source) == self.sources.app_design_source {
                app = Some(exact_forma::parse(text).map_err(|e| format!("{e:?}"))?);
                bands.insert(0, (0, source));
                continue;
            }
            let Some(home) = self.sources.home(source).filter(|p| p.ends_with(".forma")) else {
                continue;
            };
            let crate::resolve::Origin::Package { name, root, .. } = &self.sources.origins[source]
            else {
                continue;
            };
            bands.push((contract_lower::package_band_line(packages.len(), 0), source));
            packages.push(contract_syntax::DesignSource {
                path: path.display().to_string(),
                home: home.into(),
                text: text.to_string(),
                source_id: source as u32,
                package: Some(name.clone()),
                root: Some(root.display().to_string()),
                bindable: false,
            });
        }
        let Some(design) = contract_lower::with_package_designs(app, &packages) else {
            return Ok(None);
        };
        let check = || exact_forma::check_design(design, &contract_lower::forma_vocab());
        let folded = if trace {
            exact_forma::traced(check)
        } else {
            check()
        }
        .map_err(|e| format!("{e:?}"))?;
        Ok(Some(SiteDesign { folded, bands }))
    }

    /// The authored attribute and its range, before shorthand expansion.
    pub(crate) fn binding_location(
        &self,
        node: usize,
        binding: &exact_plan::BindingsRow,
    ) -> Option<(&str, exact_diag::Range)> {
        let (file, span) = self.binding_source(node, binding.kind, binding.id)?;
        let (_, text, _) = self.source_at(span)?;
        let (start, end) = crate::edits::span_byte_range(text, span)?;
        let file = file.strip_prefix(self.compiled_app_root()).ok()?.to_str()?;
        let range = exact_diag::Range::in_text(file, text, start, end);
        Some((text.get(start..end)?, range))
    }

    /// The spelling and source count for a style with its own longhand.
    /// The parser records one extent per declaration before components and
    /// classes expand, including declarations in imported editor buffers.
    pub fn style_declaration_count(&self, row: StyleId) -> Option<(&'static str, usize)> {
        use contract_lower::{style_names::STYLE_NAMES, tags::AttrTarget};
        let &(name, _, _) = STYLE_NAMES
            .iter()
            .find(|(_, _, target)| matches!(target, AttrTarget::Styles([id]) if *id == row))?;
        if !self.compiled_sources().any(|(_, text)| text.contains(name)) {
            return Some((name, 0));
        }
        let mut lines = Default::default();
        let count = self
            .sites
            .extents
            .keys()
            .filter_map(|&span| {
                let (_, text, _) = self.source_at(span)?;
                let [start, end] = self.source_range(span, span, &mut lines).ok()?;
                text.get(start as usize..end as usize)
            })
            .filter(|&token| token == name)
            .count();
        Some((name, count))
    }

    /// Style rows recorded for this node, including dial reads omitted from the plan.
    pub fn style_rows(&self, node: usize) -> impl Iterator<Item = StyleId> + '_ {
        self.sites.nodes.get(node).into_iter().flat_map(|site| {
            let omitted = site.omitted.iter().map(|r| r.0);
            site.rows.iter().map(|r| r.0).chain(omitted)
        })
    }

    /// Kinds 3/4/5 are authored/shared/default bindings. Kind 6 holds token links.
    pub(super) fn style_sites(
        &self,
        bytes: &[u8],
        design: Option<&SiteDesign>,
    ) -> Result<Vec<(u8, u64, Span, Span)>, String> {
        let mut rows = vec![];
        for (node, site) in self.sites.nodes.iter().enumerate() {
            for (row, origin) in &site.rows {
                let id = ((node as u64) << 32) | *row as u64;
                let written = origin.written();
                let span = written.map_or(site.span, |w| w.span);
                let end = self.sites.extents.get(&span).copied().unwrap_or(span);
                let kind = match origin {
                    Origin::Own(Some(_)) => 3,
                    Origin::Class(_, Some(_)) => 4,
                    _ => 5,
                };
                rows.push((kind, id, span, end));
                if kind == 4 {
                    rows.push((7, id, site.span, site.end));
                }
            }
        }
        let plan = exact_plan::Plan::decode(bytes).map_err(|e| e.to_string())?;
        let Some(design) = design else {
            return Ok(rows);
        };
        let folded = &design.folded;
        let mut lines = Default::default();
        let mut declarations = HashMap::new();
        let mut span = |name: &exact_forma::At<String>| {
            let (source, line) = design.location(name.line)?;
            self.declaration_span(source, line, name.col, &mut lines)
        };
        for (token, checked) in folded.design.tokens.iter().zip(&folded.tokens) {
            let reads = checked
                .names
                .iter()
                .chain(&checked.reads)
                .map(String::as_str)
                .collect();
            declarations.insert(checked.name.as_str(), (span(&token.name)?, reads));
        }
        for name in folded
            .design
            .params
            .iter()
            .map(|t| &t.name)
            .chain(folded.design.dials.iter().map(|d| &d.name))
        {
            declarations.insert(name.value.as_str(), (span(name)?, vec![]));
        }
        for (index, token) in plan.theme.iter().enumerate() {
            let mut links = vec![];
            token_links(&declarations, plan.str(token.name), &mut links);
            for (link, span) in links.into_iter().enumerate() {
                rows.push((6, ((index as u64) << 32) | link as u64, span, span));
            }
        }
        Ok(rows)
    }
}

fn token_links(declarations: &HashMap<&str, (Span, Vec<&str>)>, name: &str, links: &mut Vec<Span>) {
    let Some(&(span, ref names)) = declarations.get(name) else {
        return;
    };
    if links.contains(&span) {
        return;
    }
    links.push(span);
    for word in names {
        token_links(declarations, word, links);
    }
}
