//! The messages the compiler's sources give each diagnostic id, with `…` for
//! each value a `format!` fills in.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Expr, Lit, Stmt, Token};

type Bindings = BTreeMap<String, Expr>;
pub type Messages = BTreeMap<String, BTreeSet<String>>;

const CRATES: &[&str] = &["syntax", "types", "analyze", "lower", "cli", "../forma"];
const STYLE_NAMES: &str = "style_names.rs";

pub fn read() -> Messages {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut paths = Vec::new();
    for name in CRATES {
        sources(&root.join(name).join("src"), &mut paths);
    }
    let files: Vec<_> = paths
        .iter()
        .map(|path| {
            let text = std::fs::read_to_string(path).unwrap();
            syn::parse_file(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        })
        .collect();
    let mut shared = Constants::default();
    files.iter().for_each(|file| shared.visit_file(file));
    let mut functions = Functions::default();
    files.iter().for_each(|file| functions.visit_file(file));
    functions.0.retain(|_, bodies| bodies.len() == 1);
    let mut found = Messages::new();
    for file in &files {
        let mut constants = Constants(shared.0.clone());
        constants.visit_file(file);
        Reader {
            constants: &constants.0,
            functions: &functions.0,
            locals: Bindings::new(),
            found: &mut found,
        }
        .visit_file(file);
    }
    found
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy();
        if path.is_dir() && name != "tests" {
            sources(&path, out);
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") && name != STYLE_NAMES {
            out.push(path);
        }
    }
}

fn is_id(text: &str) -> bool {
    let word = |w: &str| {
        !w.is_empty()
            && w.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    };
    text.contains('-') && text.split('-').all(word)
}

fn is_sentence(text: &str) -> bool {
    let words = text.split_whitespace();
    words.filter(|w| w.chars().any(char::is_alphabetic)).count() > 1
}

fn is_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let cfg_test = || {
            attr.parse_args::<syn::Path>()
                .is_ok_and(|p| p.is_ident("test"))
        };
        attr.path().is_ident("test") || (attr.path().is_ident("cfg") && cfg_test())
    })
}

fn with_blanks(format: &str) -> String {
    let mut out = String::new();
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if matches!(c, '{' | '}') && chars.peek() == Some(&c) {
            chars.next();
            out.push(c);
        } else if c == '{' {
            chars.by_ref().find(|c| *c == '}');
            out.push('…');
        } else {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn arguments(mac: &syn::Macro) -> Vec<Expr> {
    mac.parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated)
        .map(|args| args.into_iter().collect())
        .unwrap_or_default()
}

fn literal(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Lit(lit) => match &lit.lit {
            Lit::Str(text) => Some(text.value()),
            _ => None,
        },
        _ => None,
    }
}

fn last(block: &syn::Block) -> Option<&Expr> {
    match block.stmts.last() {
        Some(Stmt::Expr(expr, None)) => Some(expr),
        _ => None,
    }
}

#[derive(Default)]
struct Constants(Bindings);

impl<'a> Visit<'a> for Constants {
    fn visit_item_const(&mut self, item: &'a syn::ItemConst) {
        self.0.insert(item.ident.to_string(), (*item.expr).clone());
    }
}

#[derive(Default)]
struct Functions(BTreeMap<String, Vec<Expr>>);

impl Functions {
    fn add(&mut self, attrs: &[syn::Attribute], name: &syn::Ident, block: &syn::Block) {
        if !is_test(attrs) {
            let bodies = self.0.entry(name.to_string()).or_default();
            bodies.extend(last(block).cloned());
        }
    }
}

impl<'a> Visit<'a> for Functions {
    fn visit_item_fn(&mut self, item: &'a syn::ItemFn) {
        self.add(&item.attrs, &item.sig.ident, &item.block);
    }

    fn visit_impl_item_fn(&mut self, item: &'a syn::ImplItemFn) {
        self.add(&item.attrs, &item.sig.ident, &item.block);
    }
}

struct Locals(Bindings);

impl Locals {
    fn of(sig: &syn::Signature, block: &syn::Block) -> Self {
        let unknown = || Expr::Verbatim(Default::default());
        let named = |arg: &syn::FnArg| match arg {
            syn::FnArg::Typed(arg) => match &*arg.pat {
                syn::Pat::Ident(name) => Some((name.ident.to_string(), unknown())),
                _ => None,
            },
            _ => None,
        };
        let mut locals = Self(sig.inputs.iter().filter_map(named).collect());
        locals.visit_block(block);
        locals
    }
}

impl<'a> Visit<'a> for Locals {
    fn visit_local(&mut self, local: &'a syn::Local) {
        if let (syn::Pat::Ident(name), Some(init)) = (&local.pat, &local.init) {
            self.0.insert(name.ident.to_string(), (*init.expr).clone());
        }
        visit::visit_local(self, local);
    }
}

struct Reader<'a> {
    constants: &'a Bindings,
    functions: &'a BTreeMap<String, Vec<Expr>>,
    locals: Bindings,
    found: &'a mut Messages,
}

impl Reader<'_> {
    fn texts(&self, expr: &Expr, depth: usize) -> Vec<String> {
        if depth == 0 {
            return Vec::new();
        }
        let next = |expr: &Expr| self.texts(expr, depth - 1);
        match expr {
            Expr::Lit(_) => literal(expr).into_iter().collect(),
            Expr::Macro(m) if m.mac.path.is_ident("format") => {
                let args = arguments(&m.mac);
                let format = args.first().and_then(literal);
                format.iter().map(|f| with_blanks(f)).collect()
            }
            Expr::Call(call) => match &*call.func {
                Expr::Path(path) => path
                    .path
                    .segments
                    .last()
                    .map(|s| self.returned(&s.ident, depth)),
                _ => None,
            }
            .unwrap_or_default(),
            Expr::MethodCall(call) => {
                let returned = self.returned(&call.method, depth);
                if returned.is_empty() && call.args.is_empty() {
                    next(&call.receiver)
                } else {
                    returned
                }
            }
            Expr::Reference(inner) => next(&inner.expr),
            Expr::Paren(inner) => next(&inner.expr),
            Expr::Block(inner) => last(&inner.block).map(next).unwrap_or_default(),
            Expr::If(branch) => {
                let mut out = last(&branch.then_branch).map(next).unwrap_or_default();
                if let Some((_, other)) = &branch.else_branch {
                    out.extend(next(other));
                }
                out
            }
            Expr::Match(arms) => arms.arms.iter().flat_map(|arm| next(&arm.body)).collect(),
            Expr::Path(path) => {
                let Some(name) = path.path.segments.last() else {
                    return Vec::new();
                };
                let name = name.ident.to_string();
                let bound = self.locals.get(&name).or_else(|| self.constants.get(&name));
                bound.map(next).unwrap_or_default()
            }
            _ => Vec::new(),
        }
    }

    fn returned(&self, function: &syn::Ident, depth: usize) -> Vec<String> {
        let name = function.to_string();
        if self.locals.contains_key(&name) {
            return Vec::new();
        }
        let bodies = self.functions.get(&name);
        bodies
            .map(|b| self.texts(&b[0], depth - 1))
            .unwrap_or_default()
    }

    fn ids(&self, expr: &Expr) -> Vec<String> {
        let texts = self.texts(expr, 4);
        if texts.iter().all(|text| is_id(text)) {
            texts
        } else {
            Vec::new()
        }
    }

    fn sentences(&self, expr: &Expr) -> Vec<String> {
        let texts = self.texts(expr, 12).into_iter();
        texts.filter(|text| is_sentence(text)).collect()
    }

    fn record(&mut self, ids: Vec<String>, sentences: Vec<String>) {
        for id in ids {
            let messages = self.found.entry(id).or_default();
            messages.extend(sentences.iter().cloned());
        }
    }

    fn pairs<'e>(&mut self, exprs: impl IntoIterator<Item = &'e Expr>) {
        let exprs: Vec<_> = exprs.into_iter().collect();
        for (at, expr) in exprs.iter().enumerate() {
            let ids = self.ids(expr);
            if ids.is_empty() {
                continue;
            }
            let mut after = exprs[at + 1..].iter().map(|e| self.sentences(e));
            let sentences = after.find(|s| !s.is_empty()).unwrap_or_default();
            self.record(ids, sentences);
        }
    }

    fn within(&mut self, locals: Locals, visit: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.locals, locals.0);
        visit(self);
        self.locals = outer;
    }
}

impl<'a> Visit<'a> for Reader<'_> {
    fn visit_item_mod(&mut self, item: &'a syn::ItemMod) {
        if !is_test(&item.attrs) {
            visit::visit_item_mod(self, item);
        }
    }

    fn visit_item_fn(&mut self, item: &'a syn::ItemFn) {
        if !is_test(&item.attrs) {
            self.within(Locals::of(&item.sig, &item.block), |reader| {
                visit::visit_item_fn(reader, item)
            });
        }
    }

    fn visit_impl_item_fn(&mut self, item: &'a syn::ImplItemFn) {
        if !is_test(&item.attrs) {
            self.within(Locals::of(&item.sig, &item.block), |reader| {
                visit::visit_impl_item_fn(reader, item)
            });
        }
    }

    fn visit_expr_call(&mut self, call: &'a syn::ExprCall) {
        self.pairs(&call.args);
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_method_call(&mut self, call: &'a syn::ExprMethodCall) {
        self.pairs(&call.args);
        visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_tuple(&mut self, tuple: &'a syn::ExprTuple) {
        self.pairs(&tuple.elems);
        visit::visit_expr_tuple(self, tuple);
    }

    fn visit_expr_struct(&mut self, item: &'a syn::ExprStruct) {
        let field = |name: &str| {
            let named =
                |f: &&syn::FieldValue| matches!(&f.member, syn::Member::Named(n) if n == name);
            item.fields.iter().find(named).map(|f| &f.expr)
        };
        let id = ["id", "code", "refusal"].into_iter().find_map(field);
        if let Some(id) = id {
            let rest = match item.rest.as_deref() {
                Some(Expr::Call(call)) => call.args.iter().collect(),
                _ => Vec::new(),
            };
            let given = field("message").into_iter().chain(rest);
            let sentences = given.flat_map(|e| self.sentences(e)).collect();
            self.record(self.ids(id), sentences);
        }
        visit::visit_expr_struct(self, item);
    }

    fn visit_macro(&mut self, mac: &'a syn::Macro) {
        let name = mac.path.segments.last().map(|s| s.ident.to_string());
        if name.is_some_and(|n| n.contains("assert") || n == "matches") {
            return;
        }
        let arguments = arguments(mac);
        if arguments.is_empty() {
            let body = mac.tokens.to_string();
            let quoted = body.split('"').filter(|text| is_id(text));
            self.record(quoted.map(String::from).collect(), Vec::new());
        }
        for expr in arguments {
            self.visit_expr(&expr);
        }
    }
}
