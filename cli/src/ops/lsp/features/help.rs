use super::*;
use contract_lower::{
    tags::{self, AttrTarget, PropTy},
    var_tokens::{whole_var, Tokens},
    vocab,
};
use contract_syntax::Param;
use lex_raw::{scan_raw, RawKind};

fn hover(text: String) -> Value {
    json!({"contents":{"kind":"plaintext","value":text}})
}

fn labels(params: &[Param]) -> Vec<String> {
    params
        .iter()
        .map(|p| {
            let ty =
                p.ty.as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_else(|| "?".into());
            format!("{}: {ty}", p.name)
        })
        .collect()
}

impl Server {
    // The checker can omit types on an unfinished program or an action prop.
    // Read the parameter declarations at the compiler's resolved destination.
    fn parameters(&self, def: &Symbol, draft: Option<Arc<str>>) -> Option<Vec<Param>> {
        let source = draft
            .or_else(|| self.docs.get(&def.file).map(|d| d.parsed.clone()))
            .or_else(|| self.text(&def.file))?;
        let parsed = completion::parse(&source)?;
        if def.kind == "fn" {
            return Some(parsed.fns.into_iter().find(|f| f.name == def.name)?.params);
        }
        let name = def.component.as_ref().unwrap_or(&def.name);
        let component = parsed.components.into_iter().find(|c| c.name == *name)?;
        Some(
            component
                .props
                .into_iter()
                .filter(Param::is_authored)
                .collect(),
        )
    }

    pub(super) fn describe(&self, def: &Symbol) -> Option<Value> {
        let kind = match def.kind.as_str() {
            "component" => {
                let params = self.parameters(def, None)?;
                return Some(hover(format!(
                    "component {}({})",
                    def.name,
                    labels(&params).join(", ")
                )));
            }
            "shape" => "type",
            kind => kind,
        };
        let mut line = format!("{kind} {}", def.name);
        let mut ty = def.ty.clone();
        if kind == "prop" && ty.is_none() {
            ty = self
                .parameters(def, None)?
                .into_iter()
                .find(|p| p.name == def.name)?
                .ty
                .map(|t| t.to_string());
        }
        if let Some(ty) = ty {
            line.push_str(": ");
            line.push_str(&ty);
        }
        Some(hover(line))
    }
}

impl Symbols {
    fn callable(&self, file: &Path, source: &str, name: &str) -> Option<&Symbol> {
        let local = self.definitions.iter().find(|d| {
            d.file == file && d.name == name && matches!(d.kind.as_str(), "component" | "fn")
        });
        local.or_else(|| {
            let parsed = completion::parse(source)?;
            let import = parsed
                .uses
                .iter()
                .flat_map(|u| &u.names)
                .find(|n| contract_syntax::UseName::local(n) == name)?;
            let edge = self.references.iter().find(|r| {
                r.file == file && (r.line, r.col) == (import.span.line, import.span.col)
            })?;
            self.definitions
                .get(edge.to?)
                .filter(|d| matches!(d.kind.as_str(), "component" | "fn"))
        })
    }
}

// Count only separators belonging to the innermost open call. The compiler
// scanner keeps punctuation in strings, comments and templates together.
struct Call<'a> {
    name: &'a str,
    start: usize,
    active: usize,
    named: Option<&'a str>,
    supplied: Vec<&'a str>,
}

fn call(prefix: &str) -> Option<Call<'_>> {
    let tokens = scan_raw(prefix);
    let template = tokens.last().filter(|t| t.kind == RawKind::Template);
    let interpolation = template.and_then(|t| t.text(prefix).rsplit_once("${"));
    if let Some((_, expr)) = interpolation.filter(|(before, _)| !before.ends_with('\\')) {
        if let Some(mut inner) = open_call(expr, scan_raw(expr)) {
            inner.start += prefix.len() - expr.len();
            return Some(inner);
        }
    }
    open_call(prefix, tokens)
}

fn open_call(prefix: &str, tokens: Vec<lex_raw::RawToken>) -> Option<Call<'_>> {
    let mut previous = None;
    let mut stack: Vec<Option<Call>> = Vec::new();
    for token in tokens.into_iter().filter(|t| !t.is_trivia()) {
        match token.text(prefix) {
            "(" => stack.push(previous.map(|t: lex_raw::RawToken| Call {
                name: t.text(prefix),
                start: t.start as usize,
                active: 0,
                named: None,
                supplied: Vec::new(),
            })),
            "[" | "{" => stack.push(None),
            "}" if stack.is_empty() => return None,
            ")" | "]" | "}" => {
                stack.pop();
            }
            "," | "=" => {
                if let Some(Some(call)) = stack.last_mut() {
                    if token.text(prefix) == "," {
                        call.active += 1;
                        if let Some(key) = call.named.take() {
                            call.supplied.push(key);
                        }
                    } else {
                        call.named = previous.map(|t| t.text(prefix));
                    }
                }
            }
            _ => {}
        }
        previous = (token.kind == RawKind::Ident).then_some(token);
    }
    stack.into_iter().rev().flatten().next()
}

impl Server {
    pub(super) fn signature(&mut self, file: &Path, pos: &Value) -> Option<Value> {
        let doc = self.docs.get(file)?;
        let (_, start, col) = self.cursor(&doc.text, pos)?;
        let Call {
            name,
            start,
            mut active,
            named,
            supplied,
        } = call(&doc.text[..start + col])?;
        let (label, params) = if let Some(f) = exact_plan::Stdlib::from_name(name) {
            let parts = contract::functions::signature_parts(f);
            if !parts.0.contains('(') {
                return None;
            }
            parts
        } else {
            // A buffer may first open with an unfinished call. A hole in its
            // place lets the compiler resolve the surrounding declarations.
            let mut source = doc.parsed.clone();
            if Arc::ptr_eq(&doc.text, &source)
                && contract_syntax::parse_source_partial_raw(&source, 0).is_err()
            {
                let rest = doc.text[start..]
                    .split_once('\n')
                    .map_or("", |(_, tail)| tail);
                source = format!("{}?\n{rest}", &doc.text[..start]).into();
            }
            self.compiler.set_contract_overlay(file, source.clone());
            let graph = self
                .compiler
                .symbols_json(file, None)
                .unwrap_or_else(|e| e.json);
            let symbols: Symbols = serde_json::from_str(&graph).ok()?;
            let def = symbols.callable(file, &source, name)?;
            let params = self.parameters(def, (def.file == file).then_some(source))?;
            if named.is_some() || !supplied.is_empty() {
                active = params.iter().position(|p| {
                    let key = p.name.as_str();
                    named.map_or_else(|| !supplied.contains(&key), |n| key == n)
                })?;
            }
            let params = labels(&params);
            (format!("{name}({})", params.join(", ")), params)
        };
        let parameters: Vec<_> = params.iter().map(|p| json!({"label":p})).collect();
        Some(
            json!({"signatures":[{"label":label,"parameters":parameters}],
                    "activeSignature":0,"activeParameter":active.min(params.len().saturating_sub(1))}),
        )
    }

    pub(super) fn vocabulary(&mut self, file: &Path, pos: &Value, show: bool) -> Option<Value> {
        let text = &self.docs.get(file)?.text;
        let (row, offset, col) = self.cursor(text, pos)?;
        let indent = row.len() - row.trim_start().len();
        let context = completion::parents(&text[..offset], indent)
            .map(completion::head)
            .find(|head| matches!(*head, "view" | "style"))?;
        let tokens = scan_raw(row);
        let token = tokens
            .iter()
            .find(|t| (t.start as usize..t.end as usize).contains(&col))?;
        let word = token.text(row);
        let left = row[..token.start as usize].trim_end();
        let right = row[token.end as usize..].trim_start();
        if token.kind == RawKind::Str {
            let property = left.strip_suffix('=')?.trim_end();
            let attr = scan_raw(property).pop()?.text(property);
            if !tags::style(attr) {
                return None;
            }
            let name = word.strip_prefix('"')?.trim_end_matches('"');
            let var = whole_var(name);
            let name = var.as_ref().map_or(name, |(key, _)| key.as_str());
            let path = contract::design_path(&self.root(file))?;
            let design = self.text(&path)?;
            let parsed = self.compiler.parse_design(&design).ok()?;
            let token = parsed.tokens.iter().find(|t| t.name.value == name)?;
            if show {
                let tokens = Tokens::from_parsed(true, Some(&parsed), true, &[], None, None);
                let kind = tokens.kind(name)?.name();
                return Some(hover(format!(
                    "token {name}: {kind} = {}",
                    token.value.value
                )));
            }
            let start = &token.name;
            let span = Span::at(start.line, start.col, start.col + name.len() as u32, 0);
            let (a, b) = contract::edits::span_byte_range(&design, span)?;
            return Some(json!({"uri":self.uri(&path)?,"range":self.range(&design,a,b)}));
        }
        if !show || token.kind != RawKind::Ident {
            return None;
        }
        let (mut text, note) = if right.starts_with('=') && !right.starts_with("==") {
            let values = vocab::literal_names(word);
            let kind = if tags::style(word) {
                "style property"
            } else {
                "attribute"
            };
            let mut note = vocab::host_note(word)
                .or_else(|| (word == "buttonStyle").then_some(vocab::BUTTON_DEFAULT_NOTE));
            let ty = if !values.is_empty() {
                values.join(" | ")
            } else if let Some(a) = vocab::compile_attr(word) {
                note = Some(a.note);
                a.accepts.into()
            } else {
                match tags::attr(word)? {
                    AttrTarget::Prop(p) | AttrTarget::InvertedBoolProp(p) => vocab::accepts(p)
                        .unwrap_or(match tags::prop_ty(p) {
                            PropTy::Str => "string",
                            PropTy::Bool => "bool",
                            PropTy::Float | PropTy::Int => "number",
                        })
                        .into(),
                    AttrTarget::Styles([first, ..]) => vocab::codec(*first),
                    AttrTarget::Handler(_) => "action".into(),
                    AttrTarget::Flex => "number or flex shorthand".into(),
                    AttrTarget::Shorthand => vocab::shorthand_rows(word)
                        .iter()
                        .map(|r| r.name())
                        .collect::<Vec<_>>()
                        .join(", "),
                    AttrTarget::RequiredLayout => "string".into(),
                    AttrTarget::Surface => "surface binding".into(),
                    AttrTarget::DataTransfer | AttrTarget::MediaMetadata => "record".into(),
                    AttrTarget::Styles([]) => return None,
                }
            };
            (format!("{kind} {word}: {ty}"), note)
        } else if left.is_empty() && context == "view" {
            let tag = tags::tag(word)?;
            (
                format!("tag {word}: {}", tag.node_type.name()),
                vocab::tag_note(word),
            )
        } else {
            return None;
        };
        if let Some(note) = note {
            text.push_str(" — ");
            text.push_str(note.split_inclusive(". ").next()?.trim());
        }
        Some(hover(text))
    }
}
