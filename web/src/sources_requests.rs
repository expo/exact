//! Writes the request that a source sends: its URL, headers and body.
use super::*;
use exact_data_seam::fetch_template::may_resolve_away;

/// Every request carrier has one admission row. The web session backend holds secrets.
#[derive(Clone, Copy, Debug)]
enum Carrier {
    Method,
    ConstantHeader,
    ArgumentHeader,
    SecretHeader,
    EmptyBody,
    JsonBody,
    GraphqlBody,
    Pointer,
}

fn carrier(row: Carrier) -> Result<(), &'static str> {
    match row {
        Carrier::Method
        | Carrier::ConstantHeader
        | Carrier::ArgumentHeader
        | Carrier::EmptyBody
        | Carrier::JsonBody
        | Carrier::GraphqlBody
        | Carrier::Pointer => Ok(()),
        Carrier::SecretHeader => Err(
            "web refuses a source secret header. Configure auth.web as a cookie-session and send the request to a same-origin backend that adds the header",
        ),
    }
}

/// Whether an argument fills a header of a read, so that two reads of one address can differ.
pub(crate) fn header_arguments(plan: &exact_plan::Plan) -> bool {
    plan.fetches.iter().any(|f| {
        let mut headers = plan.fetch_parts(f.headers);
        plan.str(f.method) == "GET" && headers.any(|(_, value)| value.contains('{'))
    })
}

/// Whether a read stays out of the browser's HTTP cache. The cache finds an answer by its address,
/// so without `Vary` it would give an answer that a header chose to the next person who asks there.
/// A language names nobody, and the page opens its event streams past the cache itself.
pub(crate) fn private_read(plan: &Plan, f: &exact_plan::FetchesRow) -> bool {
    plan.str(f.method) == "GET"
        && plan.fetch_parts(f.headers).any(|(name, value)| {
            value.contains('{') && !name.eq_ignore_ascii_case("accept-language")
        })
        && !only_streams(plan, plan.str(plan.sources[f.source.0 as usize].name))
}

pub(crate) fn private_reads(plan: &Plan) -> bool {
    plan.fetches.iter().any(|f| private_read(plan, f))
}

fn only_streams(plan: &Plan, source: &str) -> bool {
    let replies = &plan.facts.replies;
    let mut reads = (plan.resources.iter()).filter(|row| plan.str(row.source) == source);
    let sent = |op: exact_plan::bytecode::Instruction| {
        op.op == exact_plan::Opcode::Send
            && plan.str(exact_plan::StrId(op.args[1] as u32)) == source
    };
    replies.has_streams()
        && reads.clone().next().is_some()
        && reads.all(|row| replies.streams(row.name))
        && !exact_plan::bytecode::instructions(&plan.code_bytes())
            .flatten()
            .any(sent)
}

/// Sources that post a GraphQL operation, by name.
pub(crate) fn graphql<'a>(plan: &'a Plan<'_>) -> impl Iterator<Item = &'a str> + 'a {
    plan.fetches
        .iter()
        .filter(|f| plan.str(f.body) == "graphql")
        .map(|f| plan.str(plan.sources[f.source.0 as usize].name))
}

/// Established scalar string/bool requests keep their delivered closure.
pub(crate) fn carried(plan: &Plan, f: &exact_plan::FetchesRow) -> bool {
    plan.str(f.origin) == exact_plan::Plan::SERVING_ORIGIN
        || plan.fetch_server(f).is_some()
        || !f.headers.is_empty()
        || !plan.str(f.pointer).is_empty()
        || !matches!(plan.str(f.body), "" | "json")
        || (!plan.str(f.body).is_empty()
            && (!plan.fetch_parts(f.params).map(|(name, _)| name).is_sorted()
                || plan.sources[f.source.0 as usize].params.iter().any(|p| {
                    !matches!(
                        plan.type_(plan.source_params[p.0 as usize].ty).kind,
                        TypeKind::String | TypeKind::Bool
                    )
                })))
}

/// Whether an argument can make a dot segment in the address, which the browser resolves.
fn makes_dots(plan: &Plan, f: &exact_plan::FetchesRow) -> bool {
    use exact_plan::{bytecode::instructions, Opcode, StrId};
    let row = &plan.sources[f.source.0 as usize];
    let source = plan.str(row.name);
    let sent = plan.actions.iter().any(|action| {
        instructions(plan.code(action.body))
            .filter_map(Result::ok)
            .any(|op| op.op == Opcode::Send && plan.str(StrId(op.args[1] as u32)) == source)
    });
    let open = |i: usize| {
        let asks = plan
            .resources
            .iter()
            .filter(|r| plan.str(r.source) == source);
        sent || !plan.resource_pages.is_empty()
            || asks
                .filter_map(|r| r.args.iter().nth(i))
                .any(|arg| crate::routes::dot_text(plan, plan.arg(arg).expr))
    };
    may_resolve_away(plan.str(f.url), |name| {
        // The check of a server address refuses its own segments.
        let mut names = plan.fetch_parts(f.params).map(|(name, _)| name);
        let at = names.position(|n| n == name && plan.fetch_server(f) != Some(name));
        at.is_some_and(|i| {
            let ty = plan.source_params[row.params.start as usize + i].ty;
            plan.type_(ty).kind == TypeKind::String && open(i)
        })
    })
}

/// Stands for a refused address. It parses, and no browser sends a request to it.
pub(crate) const REFUSED: &str = "'about:'";

/// The check of `exact_plan::resolves_away`, written after the expression of an address. It puts
/// `REFUSED` in place of a refused one, so that the request fails on its own. A kept write looks
/// for it, as it would wait for a network.
pub(crate) fn unmoved(plan: &Plan, f: &exact_plan::FetchesRow) -> String {
    crate::resource::optional(makes_dots(plan, f), || {
        let path = plan.str(f.url).split('?').next().unwrap_or_default();
        let path = path.to_ascii_lowercase();
        // Arguments are encoded, so only the source itself can write a dot as `%2e`.
        let dot = choose(path.contains("%2e"), "(?:[.]|%2[eE])", "[.]");
        let dots = |s: &&str| matches!(s.replace("%2e", ".").as_str(), "." | "..");
        match path.split('/').filter(dots).count() {
            0 => format!(r".replace(/^[^?]*\/{dot}{{1,2}}([/?#].*|$)/,{REFUSED})"),
            // The segments that the source itself declares stay.
            own => format!(
                r".replace(/^([^?]*?\/{dot}{{1,2}}(?=[/?]|$)){{{}}}.*/,{REFUSED})",
                own + 1
            ),
        }
    })
}

pub(super) fn request_helpers(plan: &Plan) -> bool {
    plan.has_kept_mutations()
        || plan
            .fetches
            .iter()
            .any(|f| carried(plan, f) || (!transactional(plan) && !plan.str(f.body).is_empty()))
}

fn template(text: &str, names: &[&str], url: bool) -> Checked<String> {
    let mut rest = text;
    let mut parts = vec![];
    while let Some(at) = rest.find('{') {
        parts.push(quote(&rest[..at]));
        let end = rest[at..]
            .find('}')
            .ok_or("source template closing brace")?
            + at;
        let name = &rest[at + 1..end];
        if name.starts_with("secret:") {
            carrier(Carrier::SecretHeader)?;
        }
        if name == "operation" && !names.contains(&name) {
            parts.push("operation".into());
            rest = &rest[end + 1..];
            continue;
        }
        let i = names
            .iter()
            .position(|n| *n == name)
            .ok_or("source template parameter")?;
        parts.push(format!(
            "{}(args[{i}])",
            if url { "$encode" } else { "String" }
        ));
        rest = &rest[end + 1..];
    }
    parts.push(quote(rest));
    Ok(parts.join("+"))
}

/// Sort names for the wire and keep each value's declared index.
/// Writing JSON text keeps integer-like keys in that order in JavaScript.
/// `fields` pair each name with its position in `value`.
fn encode_object<'a>(
    plan: &Plan,
    fields: impl Iterator<Item = (usize, (&'a str, TypesId))>,
    value: &str,
    depth: usize,
) -> Checked<String> {
    let mut fields: Vec<_> = fields.collect();
    fields.sort_by_key(|(_, (name, _))| *name);
    let mut members = Vec::with_capacity(fields.len());
    for (index, (name, ty)) in fields {
        let key = quote(&(serde_json::to_string(name).unwrap() + ":"));
        let item = encode(plan, ty, &format!("{value}[{index}]"), depth)?;
        members.push(format!("{key}+{item}"));
    }
    if members.is_empty() {
        return Ok("'{}'".into());
    }
    Ok(format!("'{{'+{}+'}}'", members.join("+','+")))
}

/// Numbers use the runner's JavaScript spelling.
fn encode(plan: &Plan, ty: TypesId, v: &str, depth: usize) -> Checked<String> {
    reject_if(depth > 64, "source argument shape nests deeper than 64")?;
    let row = plan.type_(ty);
    Ok(match form(row.kind) {
        Form::Scalar("number") => format!("$jsonNumber({v})"),
        Form::Scalar("string") => format!("JSON.stringify({v})"),
        Form::Scalar(_) => format!("String({v})"),
        Form::Option => {
            let elem = row.elem.ok_or("option element")?;
            if plan.type_(elem).kind == TypeKind::Option {
                return Err("source nested option needs a tagged representation".into());
            }
            format!("({v}==null?'null':{})", encode(plan, elem, v, depth + 1)?)
        }
        Form::List => format!(
            "'['+{v}.map(v=>{}).join(',')+']'",
            encode(plan, row.elem.ok_or("list element")?, "v", depth + 1)?
        ),
        Form::Record => {
            let fields = row.fields.iter().map(|id| {
                let field = plan.field(id);
                (plan.str(field.name), field.ty)
            });
            encode_object(plan, fields.enumerate(), v, depth + 1)?
        }
        Form::Refused(why) => return Err(why.into()),
    })
}

/// The helpers that the requests of `plan` call.
pub(crate) fn request_helpers_js(plan: &Plan) -> String {
    let server = plan.fetches.iter().any(|f| plan.fetch_server(f).is_some());
    format!("{REQUEST_HELPERS}{}", pick(server, SERVER_HELPER))
}

/// `exact_plan::server_address`, which throws `why` where that returns nothing. The browser
/// completes an address such as `192.168.1`, so the host must come out as it was written.
/// Some URL parsers skip IDNA checks for ASCII hosts. A prefix with the IDNA dot
/// U+3002 forces the Unicode path. Bidirectional text rules apply across labels.
const SERVER_HELPER: &str = r"function $server(v,why){const at=v.replace(/\/$/,''),host=/^https:\/\/([a-z\d-]+(?:\.[a-z\d-]+)*\.?|\[[a-f\d:.]+])(?::(?!0+(?:\/|$))\d{1,5})?(\/(?!(?:\.|%2e){1,2}(\/|$))(?:%[a-f\d]{2}|[\w.~!$&'()*+,;=:@-])+)*$/i.exec(at)?.[1];if(!host||!/^https/.test(at)||/(^|\.)xn--/i.test(host)&&(!URL.canParse('https://x\u3002'+host)||host.split('.').some(l=>l.length>63&&/^xn--/i.test(l)))||!URL.canParse(at)||host[0]!='['&&new URL(at).hostname!=host.toLowerCase())throw Error(why,{cause:'error'});return at}";

pub(crate) const REQUEST_HELPERS: &str = "const $encode=v=>encodeURIComponent(String(v)).replace(/[!'()*]/g,c=>'%'+c.charCodeAt(0).toString(16).toUpperCase());function $jsonNumber(n){if(!Number.isFinite(n))throw Error('source argument is not finite');return String(n)}function $headers(h){for(const [n,v]of h)if(/[\\r\\n\\0]/.test(v))throw Error('the header `'+n+'` would have a line break');return h}";

/// The member of a request that `route_requests` reads for its timer.
pub(crate) fn limit(plan: &Plan, f: &exact_plan::FetchesRow) -> String {
    let limit = plan.request_timeout(f.source);
    limit.map_or_else(String::new, |ms| format!("timeout:{ms},"))
}

pub(crate) fn request(plan: &Plan, f: &exact_plan::FetchesRow) -> Checked<String> {
    carrier(Carrier::Method)?;
    carrier(Carrier::Pointer)?;
    let names: Vec<_> = plan.fetch_parts(f.params).map(|(n, _)| n).collect();
    let body_kind = match plan.str(f.body) {
        "" => Carrier::EmptyBody,
        "json" => Carrier::JsonBody,
        "graphql" => Carrier::GraphqlBody,
        _ => return Err("source body kind is unknown; use json".into()),
    };
    carrier(body_kind)?;
    let mut hs = vec![];
    for (n, v) in plan.fetch_parts(f.headers) {
        carrier(if v.contains("{secret:") {
            Carrier::SecretHeader
        } else if v.contains('{') {
            Carrier::ArgumentHeader
        } else {
            Carrier::ConstantHeader
        })?;
        hs.push((n, template(v, &names, false)?));
    }
    let has_body = !plan.str(f.body).is_empty();
    for header in ["Accept", "Content-Type"] {
        if header == "Content-Type" && !has_body {
            continue;
        }
        if !hs.iter().any(|(name, _)| name.eq_ignore_ascii_case(header)) {
            hs.push((header, quote("application/json")));
        }
    }
    let headers =
        crate::resource::comma(hs.into_iter().map(|(n, v)| format!("[{},{}]", quote(n), v)));
    let body = if !has_body {
        "''".into()
    } else {
        let start = plan.sources[f.source.0 as usize].params.start as usize;
        let fields = names
            .iter()
            .enumerate()
            .filter(|(_, name)| {
                plan.fetch_server(f) != Some(name) && plan.fetch_body_carries(f, name)
            })
            .map(|(i, &name)| (i, (name, plan.source_params[start + i].ty)));
        encode_object(plan, fields, "args", 0)?
    };
    let body = if matches!(body_kind, Carrier::GraphqlBody) {
        let document = serde_json::to_string(plan.str(f.document)).unwrap();
        let head = quote(&format!(r#"{{"query":{document},"variables":"#));
        format!("{head}+{body}+'}}'")
    } else {
        body
    };
    let url = plan.str(f.url);
    let mut url = match plan.fetch_server(f) {
        Some(server) => {
            let why = quote(&exact_plan::not_a_server(server));
            let i = names.iter().position(|n| *n == server);
            let i = i.ok_or("source template parameter")?;
            let path = template(&url[server.len() + 2..], &names, true)?;
            format!("$server(args[{i}],{why})+{path}")
        }
        None => template(url, &names, true)?,
    };
    if makes_dots(plan, f) {
        url = format!("({url}){}", unmoved(plan, f));
    }
    if plan.str(f.origin) == exact_plan::Plan::SERVING_ORIGIN {
        // Resolve against the document origin even when markup supplies a different base URL.
        let message = quote(exact_plan::Plan::MISSING_SERVING_ORIGIN);
        // A routed send can share the formatter defined in the early request script.
        let cause = pick(
            !plan.mutation_failures.is_empty() || queued(plan),
            ",{cause:'refused'}",
        );
        // A refused address stays as it is.
        let whole = crate::resource::optional(makes_dots(plan, f), || {
            format!("if(path==={REFUSED})return path;")
        });
        url = format!(
            "((path)=>{{const origin=globalThis.origin;if(!origin?.startsWith('https://')&&!origin?.startsWith('http://'))throw Error({message}{cause});{whole}return new URL(origin+path).href}})({url})"
        );
    }
    Ok(format!(
        "{}=>({{{}{}{}{}method:{},url:{url},body:{body},headers:$headers([{headers}])}})",
        if plan.fetch_uses_operation(f) {
            "(args,operation)"
        } else {
            "args"
        },
        limit(plan, f),
        pick(plan.answers_picture(f), "picture:true,"),
        pick(private_read(plan, f), "cache:'no-store',"),
        (plan.facts.kept_pictures.as_ref()).map_or_else(String::new, |kept| kept.mark(plan, f)),
        quote(plan.str(f.method)),
    ))
}
