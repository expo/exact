//! Contract language server over LSP 3.17 full-document sync (LLP 1209.009 D3).

mod features;

use super::check;
use exact_diag::{Diagnostic, Severity};
use exact_op::{Outcome, Request};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use url::Url;

pub fn run(request: &Request) -> Outcome {
    let mut server = Server::default();
    if !request.flag("json") {
        if let Err(e) = server.serve(request) {
            return Outcome::refused(vec![Diagnostic::new(
                exact_diag::ids::CLI_ARGUMENT_MALFORMED,
                format!("Restart the LSP connection. {e}"),
            )]);
        }
    }
    Outcome::new(server.capabilities(), "")
}

fn read(input: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut length = None;
    for line in input.by_ref().take(8192).lines() {
        let line = line?;
        if line.is_empty() {
            let mut bytes = vec![0; length.ok_or(io::ErrorKind::InvalidData)?];
            input.read_exact(&mut bytes)?;
            return Ok(Some(serde_json::from_slice(&bytes)?));
        }
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("Content-Length") {
                length = value
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n <= check::MAX_CHECK_STDIN_BYTES);
            }
        }
    }
    if length.is_some() {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(None)
}

fn send(msg: Value) -> io::Result<()> {
    let body = msg.to_string();
    let mut out = io::stdout().lock();
    write!(out, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    out.flush()
}

struct Buffer {
    text: Arc<str>,
    parsed: Arc<str>,
    fixes: Vec<(Value, exact_diag::Fix)>,
    version: i64,
    uri: String,
}

#[derive(Default)]
struct Server {
    compiler: contract::CompileSession,
    docs: BTreeMap<PathBuf, Buffer>,
    published: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
    hosts: Vec<&'static str>,
    utf8: bool,
    shutdown: bool,
}

fn path(params: &Value) -> Option<PathBuf> {
    let url = Url::parse(params["textDocument"]["uri"].as_str()?).ok()?;
    let file = url.to_file_path().ok()?;
    if url.scheme() != "file" || !check::overlays::contract_path(&file) {
        return None;
    }
    let parent = file.parent()?.canonicalize().ok()?;
    Some(
        file.canonicalize()
            .unwrap_or(parent.join(file.file_name()?)),
    )
}

impl Server {
    fn serve(&mut self, request: &Request) -> io::Result<()> {
        // Keep reading while the compiler runs. Only the serving thread owns the session.
        let (tx, rx) = mpsc::sync_channel(8);
        std::thread::spawn(move || {
            let mut input = io::stdin().lock();
            loop {
                let Some(item) = read(&mut input).transpose() else {
                    break;
                };
                let done = !matches!(&item, Ok(msg) if msg["method"] != "exit");
                if tx.send(item).is_err() || done {
                    break;
                }
            }
        });
        let mut dirty = BTreeSet::new();
        let mut next = rx.recv().ok();
        while let Some(msg) = next.transpose()? {
            let method = msg["method"].as_str().unwrap_or_default();
            let params = &msg["params"];
            if method == "exit" {
                break;
            }
            let response = msg
                .get("id")
                .map(|id| (id, self.request(method, params, &request.cwd)));
            if response.is_none() && !self.shutdown {
                if let Some(root) = self.edit(&msg) {
                    dirty.insert(root);
                }
            }
            next = rx.try_recv().ok();
            if let Some((id, mut result)) = response {
                // Do not hand out edits against a revision the client has already replaced.
                while let Some(Ok(pending)) = &next {
                    if self.shutdown || pending.get("id").is_some() {
                        break;
                    }
                    let Some(root) = self.edit(pending) else {
                        break;
                    };
                    if path(params).is_some_and(|file| self.root(&file) == root) {
                        result = Err((-32801, "Document changed"));
                    }
                    dirty.insert(root);
                    next = rx.try_recv().ok();
                }
                let reply = match result {
                    Ok(value) => json!({"jsonrpc":"2.0","id":id,"result":value}),
                    Err((code, message)) => {
                        json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
                    }
                };
                send(reply)?;
            }
            while next.is_none() && !self.shutdown {
                let Some(root) = dirty.pop_first() else { break };
                let files = self.check(request, &root);
                next = rx.try_recv().ok();
                if next.is_some() {
                    dirty.insert(root);
                    break;
                }
                self.publish(root, files)?;
            }
            next = next.or_else(|| rx.recv().ok());
        }
        Ok(())
    }

    fn capabilities(&self) -> Value {
        json!({"capabilities":{
            "positionEncoding": if self.utf8 {"utf-8"} else {"utf-16"},
            "textDocumentSync":1,
            "definitionProvider":true, "referencesProvider":true, "documentSymbolProvider":true,
            "renameProvider":true, "documentFormattingProvider":true, "codeActionProvider":true
        }})
    }

    fn request(
        &mut self,
        method: &str,
        p: &Value,
        cwd: &Path,
    ) -> Result<Value, (i32, &'static str)> {
        if self.shutdown {
            return Err((-32600, "Server has shut down"));
        }
        match method {
            "initialize" => {
                self.utf8 = p["capabilities"]["general"]["positionEncodings"]
                    .as_array()
                    .is_some_and(|list| list.iter().any(|e| e == "utf-8"));
                if let Some(hosts) = p["initializationOptions"]["hosts"].as_array() {
                    let allowed = crate::operation("check").unwrap().hosts;
                    for name in hosts {
                        let host = allowed
                            .iter()
                            .find(|h| name == **h)
                            .ok_or((-32602, "Use a host listed by exact help check"))?;
                        if !self.hosts.contains(host) {
                            self.hosts.push(host);
                        }
                    }
                }
                Ok(self.capabilities())
            }
            "shutdown" => {
                self.shutdown = true;
                Ok(Value::Null)
            }
            "textDocument/formatting"
            | "textDocument/definition"
            | "textDocument/references"
            | "textDocument/documentSymbol"
            | "textDocument/rename"
            | "textDocument/codeAction" => {
                let file = path(p).ok_or((-32602, "Open a local .contract file"))?;
                Ok(self.feature(method, p, &file, cwd).unwrap_or_default())
            }
            _ => Err((-32601, "Method not found")),
        }
    }

    fn root(&self, file: &Path) -> PathBuf {
        file.ancestors()
            .skip(1)
            .map(|p| p.join("app.contract"))
            .find(|p| self.docs.contains_key(p) || p.is_file())
            .unwrap_or_else(|| file.to_owned())
    }

    fn edit(&mut self, msg: &Value) -> Option<PathBuf> {
        let method = msg["method"].as_str()?;
        let p = &msg["params"];
        let file = path(p)?;
        let doc = &p["textDocument"];
        let text = match method {
            "textDocument/didOpen" => doc["text"].as_str()?,
            "textDocument/didChange" => {
                let change = p["contentChanges"].as_array()?.last()?;
                if !change["range"].is_null()
                    || self.docs.get(&file)?.version >= doc["version"].as_i64()?
                {
                    return None;
                }
                change["text"].as_str()?
            }
            "textDocument/didClose" => {
                let root = self.root(&file);
                self.docs.remove(&file)?;
                return Some(root);
            }
            _ => return None,
        };
        let text: Arc<str> = text.into();
        let parsed = match self.docs.get(&file) {
            Some(old) if contract_syntax::parse_source_partial_raw(&text, 0).is_err() => {
                old.parsed.clone()
            }
            _ => text.clone(),
        };
        self.docs.insert(
            file.clone(),
            Buffer {
                text,
                parsed,
                fixes: Vec::new(),
                version: doc["version"].as_i64()?,
                uri: doc["uri"].as_str()?.into(),
            },
        );
        Some(self.root(&file))
    }

    fn uri(&self, file: &Path) -> String {
        self.docs
            .get(file)
            .map(|d| d.uri.clone())
            .unwrap_or_else(|| Url::from_file_path(file).unwrap().into())
    }

    fn text(&self, file: &Path) -> Option<Arc<str>> {
        self.docs
            .get(file)
            .map(|d| d.text.clone())
            .or_else(|| std::fs::read_to_string(file).ok().map(Into::into))
    }

    fn range(&self, text: &str, start: usize, end: usize) -> Value {
        let pos = |at| {
            let prefix = &text[..text.floor_char_boundary(at)];
            let line = prefix.rsplit('\n').next().unwrap();
            let character = if self.utf8 {
                line.len()
            } else {
                line.encode_utf16().count()
            };
            json!({"line":prefix.matches('\n').count(), "character":character})
        };
        json!({"start":pos(start),"end":pos(end)})
    }

    fn check(&mut self, request: &Request, root: &Path) -> BTreeMap<PathBuf, Vec<Value>> {
        let mut files = BTreeMap::<PathBuf, Vec<Value>>::new();
        for path in self.docs.keys().filter(|p| self.root(p) == root) {
            files.entry(path.clone()).or_default();
        }
        if !files.is_empty() {
            files.entry(root.into()).or_default();
            self.compiler
                .set_contract_overlays(self.docs.iter().map(|(p, d)| (p, d.text.clone())));
            for file in files.keys() {
                if let Some(doc) = self.docs.get_mut(file) {
                    doc.fixes.clear();
                }
            }
            let mut check = request.clone();
            check.verb = "check";
            let out = check::for_hosts(&self.hosts, |host| {
                check.host = host;
                check::check_source(
                    &check,
                    &root.to_string_lossy(),
                    false,
                    Some(&mut self.compiler),
                )
                .0
            });
            for d in out.findings {
                let mut file = root.to_owned();
                let mut range = self.range("", 0, 0);
                if let Some(r) = &d.range {
                    if !r.file.starts_with("exact:") {
                        file = request.cwd.join(&r.file);
                        range = self.range(&self.text(&file).unwrap_or_default(), r.start, r.end);
                    }
                }
                if let Some(doc) = self.docs.get_mut(&file) {
                    doc.fixes
                        .extend(d.fixes.into_iter().map(|fix| (range.clone(), fix)));
                }
                let severity = if d.severity == Severity::Error { 1 } else { 2 };
                files.entry(file).or_default().push(json!({
                    "range":range,"severity":severity,"code":d.id,"source":"exact",
                    "message":d.message,"data":d.range
                }));
            }
        }
        files
    }

    fn publish(
        &mut self,
        root: PathBuf,
        mut files: BTreeMap<PathBuf, Vec<Value>>,
    ) -> io::Result<()> {
        // Clear all files from the last published revision, including removed imports.
        let previous = self.published.remove(&root).unwrap_or_default();
        if !files.is_empty() {
            self.published.insert(root, files.keys().cloned().collect());
        }
        for file in previous {
            files.entry(file).or_default();
        }
        for (file, diagnostics) in files {
            let mut params = json!({"uri":self.uri(&file),"diagnostics":diagnostics});
            if let Some(doc) = self.docs.get(&file) {
                params["version"] = json!(doc.version);
            }
            send(
                json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":params}),
            )?;
        }
        Ok(())
    }
}
