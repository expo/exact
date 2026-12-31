//! Gradle Module Metadata 1.1 (`.module`) parser and Android/JVM variant selector (LLP 1279 D6).

use super::version::{validate_coord_segment, validate_group, validate_relative_path};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GradleTarget {
    Android,
    Jvm,
}

impl GradleTarget {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Android => "android",
            Self::Jvm => "jvm",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct GradleAvailableAt {
    pub(crate) group: String,
    pub(crate) module: String,
    pub(crate) version: String,
}

#[derive(Clone, Debug)]
pub(crate) struct GradleFile {
    pub(crate) name: String,
    pub(crate) url: String,
    pub(crate) sha256: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct GradleDep {
    pub(crate) group: String,
    pub(crate) module: String,
    pub(crate) version: Option<String>,
    pub(crate) is_platform: bool,
    pub(crate) excludes: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
pub(crate) struct GradleConstraint {
    pub(crate) group: String,
    pub(crate) module: String,
    pub(crate) version: String,
}

#[derive(Clone, Debug)]
pub(crate) struct GradleVariant {
    pub(crate) name: String,
    pub(crate) attributes: BTreeMap<String, String>,
    pub(crate) available_at: Option<GradleAvailableAt>,
    pub(crate) dependencies: Vec<GradleDep>,
    pub(crate) constraints: Vec<GradleConstraint>,
    pub(crate) files: Vec<GradleFile>,
}

#[derive(Clone, Debug)]
pub(crate) struct GradleModule {
    pub(crate) variants: Vec<GradleVariant>,
}

/// Parses a Gradle `.module` JSON document, validating all coordinates and relative file URLs.
pub(crate) fn parse_gradle_module(text: &str, origin: &str) -> Result<GradleModule, String> {
    let doc: Value = serde_json::from_str(text)
        .map_err(|e| format!("invalid Gradle module metadata `{origin}`: {e}"))?;
    let variants_arr = doc
        .get("variants")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("Gradle module metadata `{origin}` is missing `variants`."))?;

    let mut variants = Vec::with_capacity(variants_arr.len());
    for item in variants_arr {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();

        let mut attributes = BTreeMap::new();
        if let Some(attrs) = item.get("attributes").and_then(Value::as_object) {
            for (k, v) in attrs {
                let s = match v {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    Value::Bool(b) => b.to_string(),
                    _ => continue,
                };
                attributes.insert(k.clone(), s);
            }
        }

        let available_at = if let Some(avail) = item.get("available-at").and_then(Value::as_object)
        {
            let group = avail
                .get("group")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let module = avail
                .get("module")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let version = avail
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            validate_group(group)?;
            validate_coord_segment(module, "module artifactId")?;
            validate_coord_segment(version, "module version")?;
            Some(GradleAvailableAt {
                group: group.to_owned(),
                module: module.to_owned(),
                version: version.to_owned(),
            })
        } else {
            None
        };

        let mut dependencies = Vec::new();
        for dep in item
            .get("dependencies")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(group) = dep.get("group").and_then(Value::as_str) else {
                continue;
            };
            let Some(module) = dep.get("module").and_then(Value::as_str) else {
                continue;
            };
            validate_group(group)?;
            validate_coord_segment(module, "dependency artifactId")?;
            let version = extract_gradle_version(dep.get("version"));
            let is_platform = dep
                .get("attributes")
                .and_then(|a| a.get("org.gradle.category"))
                .and_then(Value::as_str)
                .is_some_and(|c| matches!(c, "platform" | "enforced-platform"));
            let mut excludes = Vec::new();
            for ex in dep
                .get("excludes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let eg = ex.get("group").and_then(Value::as_str).unwrap_or("*");
                let em = ex.get("module").and_then(Value::as_str).unwrap_or("*");
                excludes.push((eg.to_owned(), em.to_owned()));
            }
            dependencies.push(GradleDep {
                group: group.to_owned(),
                module: module.to_owned(),
                version,
                is_platform,
                excludes,
            });
        }

        let mut constraints = Vec::new();
        for c in item
            .get("dependencyConstraints")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(group) = c.get("group").and_then(Value::as_str) else {
                continue;
            };
            let Some(module) = c.get("module").and_then(Value::as_str) else {
                continue;
            };
            validate_group(group)?;
            validate_coord_segment(module, "constraint artifactId")?;
            if let Some(ver) = extract_gradle_version(c.get("version")) {
                constraints.push(GradleConstraint {
                    group: group.to_owned(),
                    module: module.to_owned(),
                    version: ver,
                });
            }
        }

        let mut files = Vec::new();
        for f in item
            .get("files")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(fname) = f.get("name").and_then(Value::as_str) else {
                continue;
            };
            let url = f.get("url").and_then(Value::as_str).unwrap_or(fname);
            validate_relative_path(fname, "module file name")?;
            validate_relative_path(url, "module file url")?;
            let sha256 = f
                .get("sha256")
                .and_then(Value::as_str)
                .map(|s| s.to_ascii_lowercase());
            files.push(GradleFile {
                name: fname.to_owned(),
                url: url.to_owned(),
                sha256,
            });
        }

        variants.push(GradleVariant {
            name,
            attributes,
            available_at,
            dependencies,
            constraints,
            files,
        });
    }

    Ok(GradleModule { variants })
}

fn extract_gradle_version(val: Option<&Value>) -> Option<String> {
    let obj = val?.as_object()?;
    for key in ["strictly", "requires", "prefers"] {
        if let Some(s) = obj.get(key).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

/// Selects the best runtime library variant for `target` (`Android` or `Jvm`), or a platform
/// variant when `platform_only` is true (for BOM / platform imports).
pub(crate) fn select_variant(
    module: &GradleModule,
    target: GradleTarget,
    platform_only: bool,
) -> Option<&GradleVariant> {
    let mut best: Option<(i32, &str, &GradleVariant)> = None;
    for v in &module.variants {
        let Some(score) = score_variant(v, target, platform_only) else {
            continue;
        };
        match best {
            None => best = Some((score, v.name.as_str(), v)),
            Some((best_score, best_name, _)) => {
                if score > best_score || (score == best_score && v.name.as_str() < best_name) {
                    best = Some((score, v.name.as_str(), v));
                }
            }
        }
    }
    best.map(|(_, _, v)| v)
}

fn score_variant(v: &GradleVariant, target: GradleTarget, platform_only: bool) -> Option<i32> {
    let attr = |k: &str| v.attributes.get(k).map(String::as_str);

    let category = attr("org.gradle.category");
    if platform_only {
        if !matches!(category, Some("platform" | "enforced-platform")) {
            return None;
        }
        let usage = attr("org.gradle.usage");
        let mut score = 0;
        if usage == Some("java-runtime") {
            score += 50;
        } else if usage == Some("java-api") {
            score += 30;
        }
        if matches!(category, Some("enforced-platform")) {
            score += 5;
        }
        return Some(score);
    }

    // Never select documentation, sources, javadoc, test fixtures, or verification variants.
    if matches!(
        category,
        Some("documentation" | "verification" | "platform" | "enforced-platform")
    ) {
        return None;
    }
    if attr("org.gradle.docstype").is_some() {
        return None;
    }
    let elements = attr("org.gradle.libraryelements");
    if matches!(
        elements,
        Some("sources" | "javadoc" | "documentation" | "klib")
    ) {
        return None;
    }

    // Reject non-JVM / non-Android Kotlin Multiplatform targets (JS, Wasm, Native/iOS).
    let kmp = attr("org.jetbrains.kotlin.platform.type");
    if let Some(kt) = kmp {
        if !matches!(kt, "androidJvm" | "jvm" | "common") {
            return None;
        }
    }
    if attr("org.jetbrains.kotlin.native.target").is_some()
        || attr("org.jetbrains.kotlin.wasm.target").is_some()
        || attr("org.jetbrains.kotlin.js.compiler").is_some()
    {
        return None;
    }

    let env = attr("org.gradle.jvm.environment");
    if let Some(e) = env {
        if !matches!(e, "android" | "standard-jvm") {
            return None;
        }
    }

    // Require runtime usage (skip compile-only API/metadata variants when selecting runtime).
    let usage = attr("org.gradle.usage");
    let usage_score = match usage {
        Some("java-runtime") => 120,
        Some("kotlin-runtime") => 80,
        None => 40,
        _ => return None,
    };

    // Reject variants requiring a newer JVM than our toolchain supports.
    let max_jvm = match target {
        GradleTarget::Android => 17,
        GradleTarget::Jvm => 21,
    };
    let jvm_score = if let Some(ver_str) = attr("org.gradle.jvm.version") {
        let ver: u32 = ver_str.parse().unwrap_or(8);
        if ver > max_jvm {
            return None;
        }
        ver as i32
    } else {
        8
    };

    // Reject debug build type variants if a release or untyped variant exists (penalize heavily).
    let build_type_score = match attr("com.android.build.api.attributes.BuildTypeAttr") {
        Some("release") => 20,
        None => 10,
        Some("debug") => -100,
        Some(_) => -50,
    };

    let (env_score, kmp_score, elem_score) = match target {
        GradleTarget::Android => (
            match env {
                Some("android") => 300,
                Some("standard-jvm") => 140,
                _ => 80,
            },
            match kmp {
                Some("androidJvm") => 200,
                Some("jvm") => 100,
                Some("common") => 10,
                _ => 50,
            },
            match elements {
                Some("aar") => 40,
                Some("jar") => 25,
                Some("classes") => 10,
                _ => 15,
            },
        ),
        GradleTarget::Jvm => (
            match env {
                Some("standard-jvm") => 300,
                Some("android") => 60,
                _ => 100,
            },
            match kmp {
                Some("jvm") => 200,
                Some("androidJvm") => 40,
                Some("common") => 10,
                _ => 50,
            },
            match elements {
                Some("jar") => 40,
                Some("aar") => 15,
                Some("classes") => 10,
                _ => 15,
            },
        ),
    };

    let payload_score = if v.available_at.is_some() || !v.files.is_empty() {
        30
    } else {
        0
    };

    Some(
        usage_score
            + env_score
            + kmp_score
            + elem_score
            + build_type_score
            + jvm_score
            + payload_score,
    )
}
