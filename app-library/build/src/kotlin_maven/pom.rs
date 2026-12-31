//! Maven POM XML parsing, parent/BOM inheritance, and `${property}` interpolation.

use super::version::{validate_coord_segment, validate_group};
use super::{fetch_cached_text_with_repo, Coord};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub(super) struct PomDep {
    pub(super) group: String,
    pub(super) artifact: String,
    pub(super) version: String,
    pub(super) scope: String,
    pub(super) dep_type: Option<String>,
    pub(super) classifier: Option<String>,
    pub(super) optional: bool,
    pub(super) exclusions: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct PomModel {
    pub(super) packaging: String,
    pub(super) properties: BTreeMap<String, String>,
    pub(super) managed_versions: BTreeMap<(String, String), String>,
    pub(super) dependencies: Vec<PomDep>,
}

fn fetch_pom_model(coord: &Coord, repos: &[String], cache_root: &Path) -> Result<PomModel, String> {
    coord.validate_exact()?;
    let pom_rel = format!("{}/{}", coord.rel_dir(), coord.file_name("pom"));
    let (_, pom_text) = fetch_cached_text_with_repo(&pom_rel, repos, cache_root)?;
    parse_and_resolve_pom(coord, &pom_text, repos, cache_root)
}

pub(super) fn parse_and_resolve_pom(
    coord: &Coord,
    pom_text: &str,
    repos: &[String],
    cache_root: &Path,
) -> Result<PomModel, String> {
    let raw = parse_pom_xml(pom_text, coord)?;

    let mut props = BTreeMap::new();
    let mut managed = BTreeMap::new();
    if let Some(parent) = &raw.parent {
        parent.validate_exact()?;
        let parent_model = fetch_pom_model(parent, repos, cache_root).map_err(|e| {
            format!(
                "failed to fetch parent POM `{}` referenced by `{}`: {e}",
                parent.canonical(),
                coord.canonical()
            )
        })?;
        props.extend(parent_model.properties);
        managed.extend(parent_model.managed_versions);
    }
    props.insert("project.groupId".into(), coord.group.clone());
    props.insert("project.artifactId".into(), coord.artifact.clone());
    props.insert("project.version".into(), coord.version.clone());
    props.insert("pom.groupId".into(), coord.group.clone());
    props.insert("pom.artifactId".into(), coord.artifact.clone());
    props.insert("pom.version".into(), coord.version.clone());
    props.extend(raw.properties);

    // Import any BOMs in dependencyManagement loudly (never silently swallow missing BOMs).
    for bom in &raw.boms {
        let b_coord = Coord {
            group: interpolate(&bom.group, &props),
            artifact: interpolate(&bom.artifact, &props),
            version: interpolate(&bom.version, &props),
            classifier: None,
            packaging: Some("pom".into()),
        };
        b_coord.validate_exact()?;
        let bom_model = fetch_pom_model(&b_coord, repos, cache_root).map_err(|e| {
            format!(
                "failed to fetch BOM `{}` imported by `{}`: {e}",
                b_coord.canonical(),
                coord.canonical()
            )
        })?;
        for (k, v) in bom_model.managed_versions {
            managed.entry(k).or_insert(v);
        }
    }
    for (k, v) in raw.managed {
        let mg = interpolate(&k.0, &props);
        let ma = interpolate(&k.1, &props);
        let mv = interpolate(&v, &props);
        validate_group(&mg)?;
        validate_coord_segment(&ma, "managed artifactId")?;
        managed.insert((mg, ma), mv);
    }

    let mut deps = Vec::with_capacity(raw.dependencies.len());
    for mut d in raw.dependencies {
        d.group = interpolate(&d.group, &props);
        d.artifact = interpolate(&d.artifact, &props);
        d.version = interpolate(&d.version, &props);
        d.scope = interpolate(&d.scope, &props);
        d.dep_type = d.dep_type.map(|t| interpolate(&t, &props));
        d.classifier = d.classifier.map(|c| interpolate(&c, &props));
        deps.push(d);
    }

    let packaging = if raw.packaging.is_empty() {
        "jar".to_owned()
    } else {
        let p = interpolate(&raw.packaging, &props);
        validate_coord_segment(&p, "packaging")?;
        p
    };
    Ok(PomModel {
        packaging,
        properties: props,
        managed_versions: managed,
        dependencies: deps,
    })
}

#[derive(Default)]
struct RawPom {
    parent: Option<Coord>,
    packaging: String,
    properties: BTreeMap<String, String>,
    managed: BTreeMap<(String, String), String>,
    boms: Vec<PomDep>,
    dependencies: Vec<PomDep>,
}

fn parse_pom_xml(xml: &str, coord: &Coord) -> Result<RawPom, String> {
    let clean = strip_xml_comments(xml);
    let mut raw = RawPom::default();

    if let Some(body) = find_tag_body(&clean, "parent") {
        let g = find_tag_body(body, "groupId").unwrap_or("").trim();
        let a = find_tag_body(body, "artifactId").unwrap_or("").trim();
        let v = find_tag_body(body, "version").unwrap_or("").trim();
        if !g.is_empty() && !a.is_empty() && !v.is_empty() {
            validate_group(g)?;
            validate_coord_segment(a, "parent artifactId")?;
            validate_coord_segment(v, "parent version")?;
            raw.parent = Some(Coord {
                group: g.to_owned(),
                artifact: a.to_owned(),
                version: v.to_owned(),
                classifier: None,
                packaging: Some("pom".into()),
            });
        }
    }

    let top_no_deps = remove_section(
        &remove_section(&clean, "dependencyManagement"),
        "dependencies",
    );
    let top_no_parent = remove_section(&top_no_deps, "parent");
    if let Some(pkg) = find_tag_body(&top_no_parent, "packaging") {
        raw.packaging = pkg.trim().to_owned();
    }

    if let Some(props_body) = find_tag_body(&clean, "properties") {
        for (k, v) in parse_flat_elements(props_body) {
            raw.properties.insert(k, v);
        }
    }

    if let Some(dm) = find_tag_body(&clean, "dependencyManagement") {
        if let Some(deps_body) = find_tag_body(dm, "dependencies") {
            for dep in parse_dependency_list(deps_body, coord) {
                if dep.scope == "import" && dep.dep_type.as_deref() == Some("pom") {
                    raw.boms.push(dep);
                } else if !dep.version.is_empty() {
                    raw.managed.insert((dep.group, dep.artifact), dep.version);
                }
            }
        }
    }

    let without_dm = remove_section(&clean, "dependencyManagement");
    if let Some(deps_body) = find_tag_body(&without_dm, "dependencies") {
        raw.dependencies = parse_dependency_list(deps_body, coord);
    }
    Ok(raw)
}

fn parse_dependency_list(body: &str, self_coord: &Coord) -> Vec<PomDep> {
    let mut out = Vec::new();
    let mut rest = body;
    while let Some((dep_body, after)) = next_tag_body(rest, "dependency") {
        rest = after;
        let without_excl = remove_section(dep_body, "exclusions");
        let group = find_tag_body(&without_excl, "groupId")
            .unwrap_or(&self_coord.group)
            .trim()
            .to_owned();
        let artifact = find_tag_body(&without_excl, "artifactId")
            .unwrap_or("")
            .trim()
            .to_owned();
        if group.is_empty() || artifact.is_empty() {
            continue;
        }
        let version = find_tag_body(&without_excl, "version")
            .unwrap_or("")
            .trim()
            .to_owned();
        let scope = find_tag_body(&without_excl, "scope")
            .unwrap_or("")
            .trim()
            .to_owned();
        let dep_type = find_tag_body(&without_excl, "type")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let classifier = find_tag_body(&without_excl, "classifier")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let optional = find_tag_body(&without_excl, "optional")
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("true"));
        let mut exclusions = Vec::new();
        if let Some(ex_body) = find_tag_body(dep_body, "exclusions") {
            let mut erest = ex_body;
            while let Some((one, eafter)) = next_tag_body(erest, "exclusion") {
                erest = eafter;
                let eg = find_tag_body(one, "groupId").unwrap_or("").trim();
                let ea = find_tag_body(one, "artifactId").unwrap_or("").trim();
                if !eg.is_empty() && !ea.is_empty() {
                    exclusions.push((eg.to_owned(), ea.to_owned()));
                }
            }
        }
        out.push(PomDep {
            group,
            artifact,
            version,
            scope,
            dep_type,
            classifier,
            optional,
            exclusions,
        });
    }
    out
}

fn strip_xml_comments(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        if let Some(end) = rest[start + 4..].find("-->") {
            rest = &rest[start + 4 + end + 3..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn find_tag_body<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    next_tag_body(xml, tag).map(|(body, _)| body)
}

fn next_tag_body<'a>(xml: &'a str, tag: &str) -> Option<(&'a str, &'a str)> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut pos = 0usize;
    while let Some(rel) = xml[pos..].find(&open) {
        let idx = pos + rel;
        let after_name = idx + open.len();
        let next_ch = xml.as_bytes().get(after_name).copied();
        if !matches!(next_ch, Some(b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/')) {
            pos = after_name;
            continue;
        }
        let gt = xml[after_name..].find('>')? + after_name;
        if xml.as_bytes().get(gt.saturating_sub(1)) == Some(&b'/') {
            return Some(("", &xml[gt + 1..]));
        }
        let body_start = gt + 1;
        let mut depth = 1usize;
        let mut scan = body_start;
        while depth > 0 {
            let next_open = xml[scan..].find(&open).map(|i| scan + i);
            let next_close = xml[scan..].find(&close).map(|i| scan + i)?;
            if let Some(no) = next_open {
                if no < next_close {
                    let an = no + open.len();
                    if matches!(
                        xml.as_bytes().get(an),
                        Some(b'>' | b' ' | b'\t' | b'\n' | b'\r')
                    ) {
                        if let Some(ogt) = xml[an..].find('>') {
                            if xml.as_bytes().get(an + ogt - 1) != Some(&b'/') {
                                depth += 1;
                            }
                            scan = an + ogt + 1;
                            continue;
                        }
                    }
                    scan = an;
                    continue;
                }
            }
            depth -= 1;
            if depth == 0 {
                return Some((
                    &xml[body_start..next_close],
                    &xml[next_close + close.len()..],
                ));
            }
            scan = next_close + close.len();
        }
    }
    None
}

fn remove_section(xml: &str, tag: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let open = format!("<{tag}");
    let mut rest = xml;
    while let Some(idx) = rest.find(&open) {
        let after_name = idx + open.len();
        if !matches!(
            rest.as_bytes().get(after_name),
            Some(b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/')
        ) {
            out.push_str(&rest[..after_name]);
            rest = &rest[after_name..];
            continue;
        }
        out.push_str(&rest[..idx]);
        if let Some((_, after)) = next_tag_body(&rest[idx..], tag) {
            rest = after;
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn parse_flat_elements(xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt + 1..];
        if rest.starts_with('/') || rest.starts_with('?') || rest.starts_with('!') {
            if let Some(gt) = rest.find('>') {
                rest = &rest[gt + 1..];
            } else {
                break;
            }
            continue;
        }
        let Some(gt) = rest.find('>') else { break };
        let head = &rest[..gt];
        if head.ends_with('/') {
            rest = &rest[gt + 1..];
            continue;
        }
        let tag = head.split_whitespace().next().unwrap_or("");
        rest = &rest[gt + 1..];
        let close = format!("</{tag}>");
        if let Some(end) = rest.find(&close) {
            out.push((tag.to_owned(), rest[..end].trim().to_owned()));
            rest = &rest[end + close.len()..];
        }
    }
    out
}

fn interpolate(input: &str, props: &BTreeMap<String, String>) -> String {
    let mut cur = input.to_owned();
    for _ in 0..4 {
        if !cur.contains("${") {
            break;
        }
        let mut next = String::with_capacity(cur.len());
        let mut rest = cur.as_str();
        let mut changed = false;
        while let Some(s) = rest.find("${") {
            next.push_str(&rest[..s]);
            if let Some(e) = rest[s + 2..].find('}') {
                let key = &rest[s + 2..s + 2 + e];
                if let Some(val) = props.get(key) {
                    next.push_str(val);
                    changed = true;
                } else {
                    next.push_str(&rest[s..s + 2 + e + 1]);
                }
                rest = &rest[s + 2 + e + 1..];
            } else {
                next.push_str(&rest[s..]);
                rest = "";
                break;
            }
        }
        next.push_str(rest);
        cur = next;
        if !changed {
            break;
        }
    }
    cur
}
