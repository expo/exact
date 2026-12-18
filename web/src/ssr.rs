//! Per-request HTML-first SSR handler over `exact-static-web` and `exact-core-engine`.
//! Evaluates a compiled `exact_plan::Plan` at a request URL with per-request `DataSource`
//! answers, projects the settled DOM + CSS through `projection::project_plan` and
//! `output::open_document`, and injects a deterministic hydration payload for client ESM.

use crate::{
    census::Census,
    output::{self, DOCUMENT_END},
    plan::Plan,
    projection,
};
use exact_core_engine::{project_request_snapshot_indexed, PlanIndex};
use exact_core_route::Routes;
use exact_data_seam::DataSource;
use exact_plan::Value;
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

/// Configuration for [`SsrRenderer`].
#[derive(Clone, Debug)]
pub struct SsrConfig {
    /// App directory containing `app.contract` and `app.json` (used for asset & head resolution).
    pub app_dir: PathBuf,
    /// Document `<title>` fallback when the route does not set one.
    pub title: String,
    /// Document `<html lang>` attribute.
    pub lang: String,
    /// Optional `<script type="module" src="...">` client hydration entrypoint from the static build.
    pub client_entry: Option<String>,
    /// Optional extra `<head>` markup (meta tags, favicons, preconnects).
    pub extra_head: String,
}

/// Result of rendering one HTTP request to an HTML document.
#[derive(Clone, Debug)]
pub struct SsrDocument {
    /// Complete `<!doctype html>...</html>` response body.
    pub html: String,
    /// HTTP status code (200 for matched routes, 404 for unmatched `notfound` routes).
    pub status: u16,
    /// Route name matched by the router, if any.
    pub route: Option<String>,
    /// Settled `(resource_name, value)` pairs answered during this request.
    pub answered: Vec<(String, Value)>,
}

/// Reusable per-request SSR engine holding the decoded `Plan` and its source map. `PlanIndex` and `Routes` hold
/// `Rc`s, so each `render` builds them on the calling thread. Cheap to clone across worker threads (inner `Arc`).
#[derive(Clone)]
pub struct SsrRenderer {
    plan: Arc<exact_plan::Plan>,
    map: Arc<contract::SourceMap>,
    config: Arc<SsrConfig>,
}

impl SsrRenderer {
    /// Create a renderer from a compiled [`exact_plan::Plan`].
    pub fn new(plan: exact_plan::Plan, config: SsrConfig) -> Self {
        let plan = Arc::new(plan);
        Self {
            plan,
            map: Arc::new(contract::SourceMap::empty()),
            config: Arc::new(config),
        }
    }

    /// Access the underlying decoded plan.
    pub fn plan(&self) -> &exact_plan::Plan {
        &self.plan
    }

    /// Render `url` (path + optional query string) using `source` to answer Contract resources.
    pub fn render<D: DataSource>(
        &self,
        url: &str,
        slot_overrides: &[(&str, Value)],
        source: &mut D,
    ) -> Result<SsrDocument, String> {
        let rc_index = Rc::new(PlanIndex::new(Arc::clone(&self.plan)));
        let routes = self
            .plan
            .router
            .is_some()
            .then(|| Routes::new(&self.plan).map(Rc::new))
            .transpose()?;
        // An unmatched URL launches the `notfound` row when the table has one, and is refused otherwise.
        let route = match routes.as_deref() {
            Some(r) => r
                .launch(url)
                .ok()
                .and_then(|v| r.router(&v))
                .and_then(|router| {
                    let tab = router.tabs.into_iter().find(|t| t.name == router.tab)?;
                    tab.stack.last().map(|e| e.name.clone())
                }),
            None => None,
        };
        let not_found = routes.is_some()
            && route.as_deref().map_or(true, |name| {
                self.plan
                    .routes
                    .iter()
                    .any(|r| r.notfound && self.plan.str(r.name) == name)
            });
        let (snapshot, answered) = project_request_snapshot_indexed(
            &rc_index,
            url,
            routes,
            slot_overrides,
            |name, args| source.query(name, args).map_err(|e| e.to_string()),
        )?;
        let mut census = Census::default();
        let plan_view = Plan::new(&self.plan);
        let route_list = vec![(url.to_owned(), "index.html".to_owned())];
        let mut page = projection::project_plan(
            plan_view,
            &snapshot,
            &self.map,
            Path::new(&self.config.app_dir),
            &route_list,
            &mut census,
            (self.config.client_entry.is_some(), false),
        )
        .map_err(|d| format!("SSR projection failed: {}", d.message))?;
        if !self.config.extra_head.is_empty() {
            page.app_head.push_str(&self.config.extra_head);
        }
        let (base_css, size_css) = census.pointer.sheets();
        let mut css = String::new();
        if !base_css.is_empty() {
            css.push_str(base_css);
        }
        if !page.part_style.is_empty() {
            css.push_str(&page.part_style);
        }
        if !page.animation_style.is_empty() {
            css.push_str(&page.animation_style);
        }
        if !page.grouped_style.is_empty() {
            css.push_str(&page.grouped_style);
        }
        if !page.split_style.is_empty() {
            css.push_str(&page.split_style);
        }
        if !page.drag_style.is_empty() {
            css.push_str(&page.drag_style);
        }
        let mut html = output::open_document(
            &self.config.title,
            &self.config.lang,
            &page,
            ("", &css, size_css),
            "",
            false,
        );
        if !answered.is_empty() {
            let payload: serde_json::Map<String, serde_json::Value> = answered
                .iter()
                .map(|(k, v)| {
                    let ty = self
                        .plan
                        .resources
                        .iter()
                        .find(|r| self.plan.str(r.name) == k)
                        .map(|r| r.ty);
                    let json_v = match ty {
                        Some(t) => value_to_json_typed(&self.plan, t, v),
                        None => value_to_json(v),
                    };
                    (k.clone(), json_v)
                })
                .collect();
            let json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".into());
            html.push_str("<script id=\"__exact_ssr_data__\" type=\"application/json\">");
            html.push_str(&crate::sanitize::escape_inline_script(&json));
            html.push_str("</script>");
        }
        if let Some(entry) = &self.config.client_entry {
            html.push_str("<script type=\"module\" src=\"");
            html.push_str(&crate::sanitize::escape(entry));
            html.push_str("\"></script>");
        }
        html.push_str(DOCUMENT_END);
        Ok(SsrDocument {
            html,
            status: if not_found { 404 } else { 200 },
            route,
            answered,
        })
    }
}

/// Convert an [`exact_plan::Value`] into a JSON value for the SSR hydration payload.
pub fn value_to_json(v: &Value) -> serde_json::Value {
    match v {
        Value::Unit => serde_json::Value::Null,
        Value::Bool(b) => serde_json::Value::Bool(*b),
        Value::Number(n) => serde_json::Number::from_f64(*n)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        Value::HeapStr(_) | Value::InlineStr(_) => {
            serde_json::Value::String(v.as_str().unwrap_or_default().to_owned())
        }
        Value::Option(Some(inner)) => value_to_json(inner),
        Value::Option(None) => serde_json::Value::Null,
        Value::List(items) => serde_json::Value::Array(items.iter().map(value_to_json).collect()),
        Value::Record(fields) => {
            serde_json::Value::Array(fields.iter().map(value_to_json).collect())
        }
    }
}

/// Convert an [`exact_plan::Value`] into a typed JSON value using the `Plan`'s field names for records.
pub fn value_to_json_typed(
    plan: &exact_plan::Plan,
    ty: exact_plan::TypesId,
    v: &Value,
) -> serde_json::Value {
    let t = plan.type_(ty);
    match (t.kind, v) {
        (exact_plan::TypeKind::Option, Value::Option(Some(inner))) => match t.elem {
            Some(elem) => value_to_json_typed(plan, elem, inner),
            None => value_to_json(inner),
        },
        (exact_plan::TypeKind::Option, Value::Option(None)) => serde_json::Value::Null,
        (exact_plan::TypeKind::List, Value::List(items)) => {
            let elem = t.elem;
            serde_json::Value::Array(
                items
                    .iter()
                    .map(|item| match elem {
                        Some(e) => value_to_json_typed(plan, e, item),
                        None => value_to_json(item),
                    })
                    .collect(),
            )
        }
        (exact_plan::TypeKind::Record, Value::Record(fields)) => {
            let mut map = serde_json::Map::with_capacity(fields.len());
            for (fid, val) in t.fields.iter().zip(fields.iter()) {
                let f = &plan.fields[fid.0 as usize];
                map.insert(
                    plan.str(f.name).to_owned(),
                    value_to_json_typed(plan, f.ty, val),
                );
            }
            serde_json::Value::Object(map)
        }
        _ => value_to_json(v),
    }
}

/// Convert a `serde_json::Value` into a structured [`exact_plan::Value`] matching `ty` in `plan`.
pub fn json_to_value_typed(
    plan: &exact_plan::Plan,
    ty: exact_plan::TypesId,
    j: &serde_json::Value,
) -> Value {
    let t = plan.type_(ty);
    match t.kind {
        exact_plan::TypeKind::Unit => Value::Unit,
        exact_plan::TypeKind::Bool => Value::Bool(j.as_bool().unwrap_or(false)),
        exact_plan::TypeKind::Number => Value::Number(j.as_f64().unwrap_or(0.0)),
        exact_plan::TypeKind::String => Value::str(j.as_str().unwrap_or("")),
        exact_plan::TypeKind::Option => {
            if j.is_null() {
                Value::Option(None)
            } else if let Some(elem) = t.elem {
                Value::Option(Some(std::rc::Rc::new(json_to_value_typed(plan, elem, j))))
            } else {
                Value::Option(None)
            }
        }
        exact_plan::TypeKind::List => {
            let items: Vec<Value> = j
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .map(|el| match t.elem {
                            Some(e) => json_to_value_typed(plan, e, el),
                            None => Value::Unit,
                        })
                        .collect()
                })
                .unwrap_or_default();
            Value::list(items)
        }
        exact_plan::TypeKind::Record => {
            let obj = j.as_object();
            let fields: Vec<Value> = t
                .fields
                .iter()
                .map(|fid| {
                    let f = &plan.fields[fid.0 as usize];
                    let name = plan.str(f.name);
                    match obj.and_then(|o| o.get(name)) {
                        Some(v) => json_to_value_typed(plan, f.ty, v),
                        None => json_to_value_typed(plan, f.ty, &serde_json::Value::Null),
                    }
                })
                .collect();
            Value::record(fields)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_data_seam::DataError;

    struct StubSource;
    impl DataSource for StubSource {
        fn query(&mut self, source: &str, args: &[Value]) -> Result<Value, DataError> {
            match source {
                "loadUser" => {
                    let name = args.first().and_then(|v| v.as_str()).unwrap_or("anon");
                    Ok(Value::str(&format!("Hello, {name}!")))
                }
                _ => Err(DataError::UnknownSource(source.into())),
            }
        }
    }

    #[test]
    fn renders_dynamic_route_with_per_request_data_source() {
        let src = r#"
routes nav:
  home "/" render=request
  user "/u/:name" render=request
component App:
  derive cur = top(nav)
  resource greeting = loadUser(cur.params.name) as shape string
  view:
    column:
      h1 greeting
"#;
        let plan = contract::compile(src).expect("compile");
        let renderer = SsrRenderer::new(
            plan,
            SsrConfig {
                app_dir: PathBuf::from("."),
                title: "Test".into(),
                lang: "en".into(),
                client_entry: Some("/assets/app.js".into()),
                extra_head: String::new(),
            },
        );
        let doc = renderer
            .render("/u/ada", &[], &mut StubSource)
            .expect("render");
        assert_eq!(doc.status, 200);
        assert_eq!(doc.route.as_deref(), Some("user"));
        assert!(doc.html.contains("Hello, ada!"), "html: {}", doc.html);
        let missing = renderer
            .render("/nowhere/at/all", &[], &mut StubSource)
            .expect("render");
        assert_eq!(missing.status, 404);
        assert_eq!(missing.route, None);
        assert!(doc.html.contains("__exact_ssr_data__"));
        assert!(doc.html.contains("/assets/app.js"));
    }
}
