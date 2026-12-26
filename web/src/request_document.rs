//! The interactive document of a request: the published page of its route, with the markup and
//! the answers of the settled view (LLP 1153.004 §8).
use super::*;
use crate::{plan::Facts, projection::Page, request_answers, route_documents};
use exact_core_engine::DevStyleSnapshot;

/// The client fetches a longer answer itself.
const ANSWER_BYTES: usize = 512 * 1024;

/// What a projection of the published plan starts from, as on a thread of the publisher.
pub(super) struct Recipe {
    facts: Box<dyn Fn() -> Facts + Send + Sync>,
    census: Box<dyn Fn() -> Census + Send + Sync>,
    mode_css: BTreeMap<(String, usize), String>,
    turn_candidate: bool,
    title: String,
    digest: String,
    /// Whether a published script reads answers for this plan, in a document or in a file.
    reads: bool,
}

/// The published page of one route around the parts that a request replaces.
pub(super) struct Shell {
    /// Up to the title, up to the metadata, up to the markup, and from the first script after it.
    pub parts: [String; 4],
    classes: Vec<crate::css_sheet::Class>,
    pattern: bool,
}

impl Recipe {
    pub(super) fn new(
        plan: &Plan,
        census: &Census,
        shared: &route_documents::Shared,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Self {
        let digest = crate::web_keep::plan_digest12(plan);
        let check = request_answers::check(&digest);
        let scripts = files
            .iter()
            .filter(|(name, _)| name.ends_with(".html") || name.ends_with(".js"));
        let mut scripts = scripts.filter_map(|(_, bytes)| std::str::from_utf8(bytes).ok());
        Self {
            reads: scripts.any(|text| text.contains(&check)),
            digest,
            facts: Box::new(plan.facts.worker()),
            census: Box::new(census.inputs()),
            mode_css: shared.control_mode_css.clone(),
            turn_candidate: shared.turn_candidate,
            title: shared.title.into(),
        }
    }

    /// Projects the markup alone. The published scripts serve every view of the route.
    fn page(
        &self,
        view: &DevStyleSnapshot,
        documents: &[(String, String)],
        shell: &Shell,
    ) -> Result<Page, String> {
        let source = Plan::with_facts(view.plan(), (self.facts)());
        let mut census = (self.census)();
        census.mode_css.clone_from(&self.mode_css);
        census.pattern_cover = shell.pattern;
        census.markup_only = true;
        census.css_sheet = crate::css_sheet::Sheet::of(&shell.classes);
        let page = projection::project_plan(
            Plan::for_projection(&source, view.plan()),
            view,
            None,
            documents,
            &mut census,
            (true, self.turn_candidate),
        )
        .map_err(|d| d.message)?;
        match census.refusals.into_values().next() {
            Some(d) => Err(d.message),
            None => Ok(page),
        }
    }

    fn title(&self, page: &Page) -> String {
        projection::escape(page.head.title.as_deref().unwrap_or(&self.title))
    }
}

impl Shell {
    /// Divides the published page. The markup that a request renders must take the place of the
    /// published one, so the same projection of the published view has to write it again.
    pub(super) fn new(
        plan: &Plan,
        census: &Census,
        recipe: &Recipe,
        shared: &route_documents::Shared,
        (url, file): (&str, &str),
        html: &str,
    ) -> Result<Self, String> {
        let whole = || "The published page has no reader of answers".to_owned();
        if !recipe.reads {
            return Err(whole());
        }
        let html = html.replacen(crate::routes::requests::GUARDED_HEAD, "", 1);
        let (before, rest) = html.split_once("<title>").ok_or_else(whole)?;
        let (title, rest) = rest.split_once("</title>").ok_or_else(whole)?;
        let (head, body) = rest.split_once("</head><body").ok_or_else(whole)?;
        let mut start = body.find('>').ok_or_else(whole)? + 1;
        while body[start..].starts_with("<script") {
            start += body[start..].find("</script>").ok_or_else(whole)? + "</script>".len();
        }
        let end = start + body[start..].find("<script").ok_or_else(whole)?;
        let mut shell = Self {
            parts: Default::default(),
            classes: census.css_sheet.classes_in(head),
            pattern: shared.shells.contains(file)
                || !plan.query_params.is_empty() && !url.contains('?'),
        };
        let view = plan.boot(url).map_err(|d| d.message)?;
        let page = recipe.page(&view, shared.routes, &shell)?;
        let tags = crate::head::tags(&page.head);
        let (metadata, rest) = match head.split_once(&tags).filter(|_| !tags.is_empty()) {
            Some(around) => around,
            None if tags.is_empty() => (head, ""),
            None => return Err(whole()),
        };
        if page.html != body[start..end] || recipe.title(&page) != title {
            return Err("A request cannot render the published view of this page".into());
        }
        shell.parts = [
            format!("{before}<title>"),
            format!("</title>{metadata}"),
            format!("{rest}</head><body{}", &body[..start]),
            body[end..].to_owned(),
        ];
        Ok(shell)
    }

    pub(super) fn document(
        &self,
        recipe: &Recipe,
        settled: &DevStyleSnapshot,
        documents: &[(String, String)],
        url: &str,
        answers: Answers,
    ) -> Result<Answer, Answer> {
        let page = recipe
            .page(settled, documents, self)
            .map_err(Answer::refused)?;
        let [title, metadata, markup, scripts] = &self.parts;
        let html: [&str; 8] = [
            title,
            &recipe.title(&page),
            metadata,
            &crate::head::tags(&page.head),
            markup,
            &page.html,
            &answers.script(&recipe.digest, url),
            scripts,
        ];
        Ok(Answer {
            left_out: answers.left_out,
            ..Answer::document(page.head.status.unwrap_or(200), html.concat())
        })
    }
}

/// The replies that settled a page, in the shape that the client's own transport gives them.
#[derive(Default)]
pub(super) struct Answers {
    pub waves: usize,
    replies: BTreeMap<usize, BTreeMap<String, serde_json::Value>>,
    pub left_out: BTreeSet<String>,
}

impl Answers {
    /// Keeps a reply for the client, unless it is too long to send twice.
    pub(super) fn keep(
        &mut self,
        plan: &exact_plan::Plan,
        request: &Request,
        reply: &Reply,
    ) -> bool {
        let reply = match reply {
            Reply::Response { body, .. } if body.len() > ANSWER_BYTES => {
                self.left_out.insert(request.target.clone());
                return false;
            }
            Reply::Response {
                status: status @ 200..=299,
                body,
                ..
            } => {
                // As `Response.text()` decodes a body.
                let body = String::from_utf8_lossy(body);
                json!({"status": status, "body": body.strip_prefix('\u{feff}').unwrap_or(&body)})
            }
            // What went wrong between the server and its upstream stays on the server.
            Reply::Response { status, .. } => json!({"status": status}),
            Reply::Failed { kind, .. } => json!({"kind": format!("{kind:?}")}),
            Reply::Called(_) | Reply::Durable(_) => return true,
        };
        if let Some(index) = plan
            .resources
            .iter()
            .position(|r| plan.str(r.name) == request.target)
        {
            let replies = self.replies.entry(index).or_default();
            replies.insert(request.url.clone(), reply);
        }
        true
    }

    fn script(&self, digest: &str, url: &str) -> String {
        let indices = crate::resource::comma(self.replies.keys()).replace(',', " ");
        let data = json!(self.replies).to_string();
        // The opening script cannot tell what it does not start, so it asks for the whole page.
        let rest = pick(!self.left_out.is_empty(), r#" data-exact-rest="1""#);
        format!(
            r#"<script type="application/json" {}="{indices}" data-exact-plan="{digest}" data-exact-url="{}" data-exact-waves="{}"{rest}>{}</script>"#,
            request_answers::MARK,
            projection::escape(url),
            self.waves,
            crate::sanitize::escape_inline_script(&data)
        )
    }
}
