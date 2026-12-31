//! Canonical digest pinning compiled app code across signed OTA updates (LLP 1172.014 E7).
//!
//! Editing `app.contract` UI/screens or `app.ts` leaves the digest unchanged so OTA updates apply
//! while the compiled library in the binary stays intact. Editing the compiled source, its Cargo
//! dependencies or local modules/headers, its grants, any Contract source signature/type it
//! exports, or any `exact:app`/`exact:table` direct function changes the digest and refuses the
//! update until a new binary ships.

use crate::{capabilities, cargo_toml, detect, direct, grants, Language};
use exact_plan::{Plan, TypeKind, TypesId, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const DOMAIN: &[u8] = b"exact.app-code.v1\0";

/// Returns a 64-hex SHA-256 digest pinning the compiled app code and its ABI boundary with `plan`,
/// or `Ok(None)` if `app` has no compiled app code file.
pub fn delivery_digest(
    app: &Path,
    plan: &Plan,
    manifest: &serde_json::Value,
) -> Result<Option<String>, String> {
    let Some((lang, main_file)) = detect(app)? else {
        return Ok(None);
    };
    let text =
        fs::read_to_string(&main_file).map_err(|e| format!("{}: {e}", main_file.display()))?;
    let mut exported = lang.sources_in(&text)?;
    exported.sort();

    let mut hash = Sha256::new();
    let mut feed = |bytes: &[u8]| {
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    };

    feed(DOMAIN);
    feed(lang.id().as_bytes());
    feed(&capabilities::ABI_VERSION.to_le_bytes());
    feed(&Value::ENCODING_VERSION.to_le_bytes());
    feed(grants(manifest)?.as_bytes());

    let app_canon = app.canonicalize().unwrap_or_else(|_| app.to_path_buf());
    match lang {
        Language::Rust => {
            let mut rust_files = BTreeMap::new();
            collect_rust_modules(&app_canon, &main_file, &mut rust_files)?;
            feed(&(rust_files.len() as u64).to_le_bytes());
            for (rel, bytes) in &rust_files {
                feed(rel.as_bytes());
                feed(bytes);
            }
            let author = cargo_toml::load(app)?;
            feed(&[u8::from(author.present)]);
            if author.present {
                let mut cargo_files = BTreeMap::new();
                for path in &author.files {
                    if path.is_file() {
                        let key = display_rel(&app_canon, path);
                        let bytes =
                            fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
                        cargo_files.insert(key, bytes);
                    }
                    // For path dependencies (`<dep>/Cargo.toml`), include all `.rs` files in `<dep>`.
                    if path.file_name().and_then(|n| n.to_str()) == Some("Cargo.toml")
                        && path.parent().is_some_and(|p| p != app && p != app_canon)
                    {
                        if let Some(dep_root) = path.parent() {
                            let prefix = display_rel(&app_canon, dep_root);
                            collect_dir_ext(&prefix, dep_root, dep_root, "rs", &mut cargo_files)?;
                        }
                    }
                }
                feed(&(cargo_files.len() as u64).to_le_bytes());
                for (key, bytes) in &cargo_files {
                    feed(key.as_bytes());
                    feed(bytes);
                }
            }
            let surface = direct::inspect(app)?;
            feed(format!("{surface:?}").as_bytes());
        }
        Language::C => {
            let mut c_files = BTreeMap::new();
            collect_c_includes(&app_canon, &main_file, &mut c_files)?;
            feed(&(c_files.len() as u64).to_le_bytes());
            for (rel, bytes) in &c_files {
                feed(rel.as_bytes());
                feed(bytes);
            }
        }
        Language::Swift | Language::Kotlin => {
            feed(lang.file_name().as_bytes());
            feed(text.as_bytes());
        }
    }

    // Exported names declared by the compiled file itself.
    feed(&(exported.len() as u64).to_le_bytes());
    for name in &exported {
        feed(name.as_bytes());
    }

    // Active Contract source signatures answered by the compiled file.
    let exported_set: BTreeSet<&str> = exported.iter().map(String::as_str).collect();
    let mut active: Vec<_> = plan
        .sources
        .iter()
        .filter(|row| {
            let name = plan.str(row.name);
            exported_set.contains(name)
                && !exact_plan::runner_owned_source(name)
                && plan.module_named(name).is_none()
                && plan.fetch_named(name).is_none()
        })
        .collect();
    active.sort_by_key(|row| plan.str(row.name));
    feed(&(active.len() as u64).to_le_bytes());
    for row in active {
        feed(plan.str(row.name).as_bytes());
        feed(&(row.params.len as u64).to_le_bytes());
        for param_id in row.params.iter() {
            let ty = plan.source_params[param_id.0 as usize].ty;
            let mut sig = Vec::new();
            encode_type(plan, ty, 0, &mut sig)?;
            feed(&sig);
        }
        let mut ret = Vec::new();
        encode_type(plan, row.ty, 0, &mut ret)?;
        feed(&ret);
    }

    Ok(Some(format!("{:x}", hash.finalize())))
}

fn display_rel(root: &Path, path: &Path) -> String {
    let canon = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    canon
        .strip_prefix(root)
        .unwrap_or(&canon)
        .to_string_lossy()
        .replace('\\', "/")
}

fn collect_dir_ext(
    prefix: &str,
    base: &Path,
    dir: &Path,
    ext: &str,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            if path.file_name().and_then(|n| n.to_str()) == Some("target") {
                continue;
            }
            collect_dir_ext(prefix, base, &path, ext, out)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some(ext) {
            let rel = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let key = format!("{prefix}/{rel}");
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            out.insert(key, bytes);
        }
    }
    Ok(())
}

fn collect_rust_modules(
    app_root: &Path,
    file: &Path,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    let key = display_rel(app_root, file);
    if out.contains_key(&key) {
        return Ok(());
    }
    let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    out.insert(key, bytes);
    let Ok(parsed) = syn::parse_file(&text) else {
        return Ok(());
    };
    let Some(dir) = file.parent() else {
        return Ok(());
    };
    let is_root_file = file
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "app.rs" || n == "mod.rs");
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let sub_dir = if is_root_file {
        dir.to_path_buf()
    } else {
        dir.join(stem)
    };
    for item in parsed.items {
        let syn::Item::Mod(m) = item else {
            continue;
        };
        if m.content.is_some() {
            continue;
        }
        let explicit = m.attrs.iter().find_map(|attr| {
            if !attr.path().is_ident("path") {
                return None;
            }
            let syn::Meta::NameValue(nv) = &attr.meta else {
                return None;
            };
            let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(s),
                ..
            }) = &nv.value
            else {
                return None;
            };
            Some(s.value())
        });
        let name = m.ident.to_string();
        let candidate = if let Some(rel) = explicit {
            let p = dir.join(&rel);
            p.is_file().then_some(p)
        } else {
            [
                sub_dir.join(format!("{name}.rs")),
                sub_dir.join(&name).join("mod.rs"),
            ]
            .into_iter()
            .find(|p| p.is_file())
        };
        if let Some(child) = candidate {
            let canon = child.canonicalize().unwrap_or(child);
            if canon.starts_with(app_root) {
                collect_rust_modules(app_root, &canon, out)?;
            }
        }
    }
    Ok(())
}

fn collect_c_includes(
    app_root: &Path,
    file: &Path,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    let key = display_rel(app_root, file);
    if out.contains_key(&key) {
        return Ok(());
    }
    let bytes = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    out.insert(key, bytes);
    let Some(dir) = file.parent() else {
        return Ok(());
    };
    for line in text.lines() {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix("#include") else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix('"') else {
            continue;
        };
        let Some((inc, _)) = rest.split_once('"') else {
            continue;
        };
        let candidate = dir.join(inc);
        if candidate.is_file() {
            let canon = candidate.canonicalize().unwrap_or(candidate);
            if canon.starts_with(app_root) {
                collect_c_includes(app_root, &canon, out)?;
            }
        }
    }
    Ok(())
}

fn encode_type(plan: &Plan, ty: TypesId, depth: usize, out: &mut Vec<u8>) -> Result<(), String> {
    if depth > 64 {
        return Err("Compiled app code source type nests deeper than 64.".into());
    }
    let row = plan.type_(ty);
    match row.kind {
        TypeKind::Number => out.push(0),
        TypeKind::Bool => out.push(1),
        TypeKind::String => out.push(2),
        TypeKind::Unit => out.push(3),
        TypeKind::Option => {
            out.push(5);
            let elem = row.elem.ok_or("Option type has no element")?;
            encode_type(plan, elem, depth + 1, out)?;
        }
        TypeKind::List => {
            out.push(6);
            let elem = row.elem.ok_or("List type has no element")?;
            encode_type(plan, elem, depth + 1, out)?;
        }
        TypeKind::Record => {
            out.push(7);
            out.extend_from_slice(&(row.fields.len as u32).to_le_bytes());
            for id in row.fields.iter() {
                let field = plan.field(id);
                let name = plan.str(field.name).as_bytes();
                out.extend_from_slice(&(name.len() as u32).to_le_bytes());
                out.extend_from_slice(name);
                encode_type(plan, field.ty, depth + 1, out)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::delivery_digest;
    use exact_plan::builder::PlanBuilder;
    use serde_json::json;
    use std::fs;

    fn plan_with_source(
        source: &str,
        ret: exact_plan::TypeKind,
        extra_source: Option<&str>,
    ) -> exact_plan::Plan {
        let mut b = PlanBuilder::new(0, 0);
        let ty = b.primitive(ret);
        b.source(source, &[], ty);
        if let Some(extra) = extra_source {
            let sty = b.primitive(exact_plan::TypeKind::String);
            b.source(extra, &[], sty);
        }
        b.finish().unwrap()
    }

    #[test]
    fn digest_survives_ts_and_ui_edits_and_catches_code_type_and_grant_changes() {
        let temp = tempfile::tempdir().unwrap();
        let app = temp.path();
        let manifest = json!({ "app": { "id": "dev.exact.pin", "name": "Pin" } });
        let rs = "use exact_app::Error;\n#[derive(Default)]\nstruct App;\nexact_app::export!(App: greeting);\nimpl App { async fn greeting(&self) -> Result<String, Error> { Ok(\"v1\".into()) } }\n";
        fs::write(app.join("app.rs"), rs).unwrap();
        fs::write(
            app.join("app.ts"),
            "export function label(): string { return \"v1\"; }\n",
        )
        .unwrap();
        fs::write(
            app.join("app.contract"),
            "component App:\n  resource g = greeting() as shape string\n  view:\n    text g\n",
        )
        .unwrap();

        let p1 = plan_with_source("greeting", exact_plan::TypeKind::String, Some("label"));
        let d1 = delivery_digest(app, &p1, &manifest).unwrap().unwrap();
        assert_eq!(d1.len(), 64);

        // Editing app.ts or adding another app.ts source leaves the compiled digest identical.
        fs::write(
            app.join("app.ts"),
            "export function label(): string { return \"v2\"; }\n",
        )
        .unwrap();
        let p_ts_edit = plan_with_source("greeting", exact_plan::TypeKind::String, Some("otherTs"));
        let d_ts = delivery_digest(app, &p_ts_edit, &manifest)
            .unwrap()
            .unwrap();
        assert_eq!(
            d1, d_ts,
            "TS-only edit must keep compiled app code digest identical"
        );

        // Editing app.rs changes the digest.
        fs::write(app.join("app.rs"), rs.replace("v1", "v2")).unwrap();
        let d_rs = delivery_digest(app, &p1, &manifest).unwrap().unwrap();
        assert_ne!(d1, d_rs, "app.rs edit must change compiled app code digest");
        fs::write(app.join("app.rs"), rs).unwrap();

        // Changing the Contract return type of an exported source changes the digest.
        let p_num = plan_with_source("greeting", exact_plan::TypeKind::Number, None);
        let d_type = delivery_digest(app, &p_num, &manifest).unwrap().unwrap();
        assert_ne!(
            d1, d_type,
            "exported source signature change must change digest"
        );

        // Changing grants changes the digest.
        let manifest_grant = json!({
            "app": { "id": "dev.exact.pin", "name": "Pin" },
            "grants": ["net.fetch https://example.com"]
        });
        let d_grant = delivery_digest(app, &p1, &manifest_grant).unwrap().unwrap();
        assert_ne!(d1, d_grant, "grant change must change digest");
    }
}
