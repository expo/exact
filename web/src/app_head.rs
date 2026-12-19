//! Local head entries use the same asset checks, fingerprints and cache as images.
use super::{hashed_path, Collected};
use crate::plan::Plan;
use exact_diag::Diagnostic;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

enum Tag {
    Script,
    Style,
    Icon(usize),
}

#[derive(Default)]
pub(crate) struct Head {
    entries: Vec<(String, Tag)>,
    install: Value,
}

fn same_origin_path(path: &str) -> bool {
    path.starts_with('/')
        && !path.starts_with("//")
        && !path.contains('\\')
        && !path.chars().any(char::is_control)
}

fn share_target(
    plan: &Plan,
    target: &Value,
    warnings: &mut Vec<Diagnostic>,
) -> Result<Value, String> {
    let action = target["action"]
        .as_str()
        .filter(|path| same_origin_path(path))
        .ok_or("share_target.action needs a same-origin path")?;
    // Only the compiled table knows which paths pages= publishes.
    if plan.route_pattern(action).is_none() {
        return Err(format!(
            "Set share_target.action to a published route. No page matches {action:?}"
        ));
    }
    let mut params = Map::new();
    for key in ["title", "text", "url"] {
        if let Some(name) = target["params"][key].as_str() {
            if params.values().any(|value| value == name) {
                return Err("Use distinct names for the fields in share_target.params".into());
            }
            params.insert(key.into(), name.into());
        }
    }
    if params.is_empty() {
        return Err(
            "For a web share, name a title, text or url field in share_target.params".into(),
        );
    }
    if target["method"] == "POST"
        || target["params"].get("files").is_some()
        || target["enctype"] == "multipart/form-data"
    {
        let mut warning = Diagnostic::new(
            crate::diagnostic::SHARE_TARGET,
            "The static site receives share_target text fields as GET query parameters. It cannot receive POST requests or files.",
        );
        warning.doc = "web/README.md#refusals".into();
        warnings.push(warning);
    }
    Ok(json!({
        "action": action,
        "method": "GET",
        "enctype": "application/x-www-form-urlencoded",
        "params": params,
    }))
}

impl Head {
    pub(crate) fn read(
        plan: &Plan,
        m: &Value,
        warnings: &mut Vec<Diagnostic>,
    ) -> Result<Self, String> {
        let mut head = Self::default();
        let rows: &[Value] = match m.pointer("/host/web/head") {
            None => &[],
            Some(Value::Array(rows)) => rows,
            Some(_) => return Err("host.web.head needs an array".into()),
        };
        for row in rows {
            if let Some(script) = row.get("script") {
                if script["defer"] != true || script.as_object().is_none_or(|s| s.len() != 2) {
                    return Err("host.web.head script needs src and defer=true".into());
                }
                head.add(&script["src"], &[".js"], Tag::Script)?;
            } else if let Some(link) = row.get("link") {
                if link["rel"] != "stylesheet" || link.as_object().is_none_or(|s| s.len() != 2) {
                    return Err("host.web.head link needs href and rel=stylesheet".into());
                }
                head.add(&link["href"], &[".css"], Tag::Style)?;
            } else {
                return Err("host.web.head supports stylesheet links and deferred scripts".into());
            }
            if row.as_object().is_none_or(|r| r.len() != 1) {
                return Err("host.web.head needs one tag per entry".into());
            }
        }
        let icons = m["icons"].as_array().filter(|a| !a.is_empty());
        let mut public = Map::new();
        if let Some(target) = m.get("share_target") {
            if icons.is_none() || !m["start_url"].is_string() {
                return Err(
                    "To publish share_target, set start_url and list at least one icon in icons"
                        .into(),
                );
            }
            public.insert("share_target".into(), share_target(plan, target, warnings)?);
        }
        let Some(icons) = icons else {
            return Ok(head);
        };
        for key in [
            "id",
            "name",
            "short_name",
            "display",
            "start_url",
            "theme_color",
            "background_color",
        ] {
            if let Some(value) = m[key].as_str() {
                if key == "start_url" && !same_origin_path(value) {
                    return Err("start_url needs a same-origin path".into());
                }
                public.insert(key.into(), value.into());
            }
        }
        if let Some(mode) = m
            .pointer("/launch_handler/client_mode")
            .and_then(Value::as_str)
        {
            public.insert("launch_handler".into(), json!({"client_mode":mode}));
        }
        let mut projected = Vec::new();
        for (i, icon) in icons.iter().enumerate() {
            head.add(
                &icon["src"],
                &[".png", ".svg", ".ico", ".webp"],
                Tag::Icon(i),
            )?;
            let mut item = Map::new();
            for key in ["sizes", "type", "purpose"] {
                if let Some(value) = icon[key].as_str() {
                    item.insert(key.into(), value.into());
                }
            }
            projected.push(Value::Object(item));
        }
        public.insert("icons".into(), projected.into());
        head.install = Value::Object(public);
        Ok(head)
    }

    fn add(&mut self, value: &Value, suffixes: &[&str], tag: Tag) -> Result<(), String> {
        let path = value.as_str().unwrap_or_default();
        let path = path.strip_prefix('/').unwrap_or(path);
        if !path.starts_with("assets/")
            || !path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
            || !suffixes.iter().any(|suffix| path.ends_with(suffix))
        {
            return Err(format!(
                "Web head asset {path:?} needs a local assets/ path of type {}",
                suffixes.join(", ")
            ));
        }
        self.entries.push((path.into(), tag));
        Ok(())
    }

    pub(super) fn sources(&self) -> Vec<String> {
        self.entries.iter().map(|(path, _)| path.clone()).collect()
    }

    pub(super) fn emit(mut self, into: &mut Collected) {
        for (path, tag) in self.entries {
            let url = format!("/{}", into.fingerprints[&path].published_path);
            match tag {
                Tag::Script => into
                    .head
                    .push_str(&format!(r#"<script defer src="{url}"></script>"#)),
                Tag::Style => into
                    .head
                    .push_str(&format!(r#"<link rel="stylesheet" href="{url}">"#)),
                Tag::Icon(i) => {
                    if i == 0 {
                        into.head
                            .push_str(&format!(r#"<link rel="icon" href="{url}">"#));
                    }
                    self.install["icons"][i]["src"] = url.into();
                }
            }
        }
        if self.install["start_url"].is_string() {
            let bytes = self.install.to_string().into_bytes();
            let path = hashed_path(
                "assets/app.webmanifest",
                &format!("{:x}", Sha256::digest(&bytes)),
            );
            into.head
                .push_str(&format!(r#"<link rel="manifest" href="/{path}">"#));
            into.files.insert(path, bytes);
        }
    }
}
