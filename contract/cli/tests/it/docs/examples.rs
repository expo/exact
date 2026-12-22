//! Fence and assembly rules shared by the guide compiler and CLI target tests.
use std::path::{Path, PathBuf};

/// One fenced block: its document, the line of its opening fence, its info
/// string, its body, and the nearest `contract` block before it in the same
/// section (the one a `ts` block's types come from).
pub(crate) struct Block {
    pub(crate) doc: PathBuf,
    pub(crate) line: usize,
    /// A recipe defaults to all three beta targets until a visible Targets line.
    pub(crate) targets: Vec<String>,
    pub(crate) info: String,
    pub(crate) body: String,
    pub(crate) contract: Option<String>,
    /// The nearest `forma` block before it in the same section: the app's
    /// design (`app.forma`, LLP 1121 D2), which a `contract` block names.
    pub(crate) design: Option<String>,
    /// The `<!-- check: … -->` marker on the line before the fence, if any:
    /// `app`, `route <name>` or `file`. Marked blocks are parts of one app
    /// and are compiled assembled, not one by one.
    pub(crate) check: Option<String>,
}

impl Block {
    pub(crate) fn at(&self) -> String {
        format!("{}:{}", self.doc.display(), self.line)
    }
}

/// The fenced blocks of every document, in order. A heading outside a fence
/// ends a section, so a `ts` block never pairs with an earlier section's
/// Contract. A `ts` block after a split app's marked blocks pairs with the
/// app they assemble, not with the last fragment.
pub(crate) fn read(doc: &Path, shown: &Path) -> Vec<Block> {
    let mut out = Vec::new();
    let text = std::fs::read_to_string(doc).unwrap();
    let mut targets = vec!["web".into(), "ios".into(), "android".into()];
    let mut open: Option<(usize, String, String)> = None;
    let mut contract: Option<String> = None;
    let mut design: Option<String> = None;
    let mut marker: Option<String> = None;
    let mut pending: Option<String> = None;
    let mut split: Vec<(String, String)> = Vec::new();
    let mut after_split = false;
    for (index, line) in text.lines().enumerate() {
        match &mut open {
            Some((start, info, body)) => {
                if line.trim() == "```" {
                    let mut block = Block {
                        doc: shown.to_owned(),
                        targets: targets.clone(),
                        line: *start,
                        info: std::mem::take(info),
                        body: std::mem::take(body),
                        contract: contract.clone(),
                        design: design.clone(),
                        check: pending.take(),
                    };
                    if block.info == "ts" && after_split {
                        let parts: Vec<(&str, &str)> = split
                            .iter()
                            .map(|(c, b)| (c.as_str(), b.as_str()))
                            .collect();
                        block.contract = Some(assemble(&parts).0);
                    }
                    if block.info == "forma" {
                        design = Some(block.body.clone());
                    }
                    if block.info == "contract" {
                        contract = Some(block.body.clone());
                        after_split = block.check.is_some();
                        if let Some(check) = &block.check {
                            split.push((check.clone(), block.body.clone()));
                        }
                    }
                    out.push(block);
                    open = None;
                } else {
                    body.push_str(line);
                    body.push('\n');
                }
            }
            None => {
                if let Some(info) = line.strip_prefix("```") {
                    pending = marker.take();
                    open = Some((index + 1, info.trim().to_string(), String::new()));
                } else {
                    marker = line
                        .trim()
                        .strip_prefix("<!-- check:")
                        .and_then(|rest| rest.strip_suffix("-->"))
                        .map(|m| m.trim().to_string());
                    if let Some(list) = line.strip_prefix("**Targets** ") {
                        targets = list.split(", ").map(str::to_ascii_lowercase).collect();
                        assert!(
                            targets.iter().all(|t| matches!(
                                t.as_str(),
                                "web" | "ios" | "android" | "macos" | "linux"
                            )),
                            "{}: bad targets {list}",
                            shown.display()
                        );
                    }
                    if line.starts_with('#') {
                        contract = None;
                        design = None;
                        after_split = false;
                    }
                }
            }
        }
    }
    assert!(open.is_none(), "{}: unclosed fence", shown.display());
    out
}

/// The app a guide's marked blocks make, in order: the `app` blocks, each
/// `route <name>` block in place of its placeholder, each `file` block
/// appended; and what is wrong with a part, by its index.
pub(crate) fn assemble(parts: &[(&str, &str)]) -> (String, Vec<(usize, String)>) {
    let mut wrong = Vec::new();
    let mut app = String::new();
    for (_, body) in parts.iter().filter(|(check, _)| *check == "app") {
        app.push_str(body);
    }
    let mut filled = std::collections::HashSet::new();
    for (i, (check, body)) in parts.iter().enumerate() {
        let known = *check == "app"
            || *check == "file"
            || check
                .strip_prefix("route ")
                .is_some_and(|n| !n.trim().is_empty());
        if !known {
            wrong.push((
                i,
                format!("unknown check marker `{check}` (use `app`, `file` or `route <name>`)"),
            ));
            continue;
        }
        if let Some(name) = check.strip_prefix("route ") {
            let name = name.trim();
            if !filled.insert(name.to_string()) {
                wrong.push((i, format!("route `{name}` is filled twice")));
                continue;
            }
            match fill_route(&app, name, body) {
                Some(filled) => app = filled,
                None => wrong.push((
                    i,
                    format!("no `if e.name == \"{name}\"` placeholder in the app blocks"),
                )),
            }
        }
    }
    for (_, body) in parts.iter().filter(|(check, _)| *check == "file") {
        app.push('\n');
        app.push_str(body);
    }
    (app, wrong)
}

/// The app with the route's block in place of the lines under
/// `if e.name == "<name>"` (the placeholder screen and its comment).
fn fill_route(app: &str, name: &str, route: &str) -> Option<String> {
    let lines: Vec<&str> = app.lines().collect();
    let head = format!("if e.name == \"{name}\"");
    let at = lines.iter().position(|l| l.trim() == head)?;
    let depth = lines[at].len() - lines[at].trim_start().len();
    let mut end = at + 1;
    while end < lines.len() {
        let l = lines[end];
        if !l.trim().is_empty() && l.len() - l.trim_start().len() <= depth {
            break;
        }
        end += 1;
    }
    let pad = " ".repeat(depth + 2);
    let mut out: Vec<String> = lines[..=at].iter().map(|l| l.to_string()).collect();
    for l in route.lines() {
        out.push(if l.trim().is_empty() {
            String::new()
        } else {
            format!("{pad}{l}")
        });
    }
    out.extend(lines[end..].iter().map(|l| l.to_string()));
    let mut s = out.join("\n");
    s.push('\n');
    Some(s)
}

/// A 10 ms, 48 kHz, 16-bit mono WAV of silence.
fn wav() -> Vec<u8> {
    let data = 480u32 * 2;
    let mut b = b"RIFF".to_vec();
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&[1, 0, 1, 0]);
    b.extend_from_slice(&48_000u32.to_le_bytes());
    b.extend_from_slice(&96_000u32.to_le_bytes());
    b.extend_from_slice(&[2, 0, 16, 0]);
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    b.resize(b.len() + data as usize, 0);
    b
}

/// A one-colour icon: one filled path under its viewBox.
const ICON_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M8 5v14l11-7z"/></svg>"#;

pub(crate) fn write(root: &Path, name: &str, bytes: impl AsRef<[u8]>) {
    assert!(
        Path::new(name)
            .components()
            .all(|p| matches!(p, std::path::Component::Normal(_))),
        "{name}"
    );
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

pub(crate) fn write_data(dir: &Path, blocks: &[Block]) {
    for block in blocks {
        if let Some(("json" | "md" | "txt", name)) = block.info.split_once(' ') {
            write(dir, name.trim(), &block.body);
        }
    }
}

impl Block {
    /// The compiler opens declared sounds and Forma icons during lowering.
    pub(crate) fn write_assets(&self, dir: &Path, app: &str) {
        for line in app.lines() {
            if let Some(name) = line
                .strip_prefix("sound \"")
                .and_then(|s| s.strip_suffix('"'))
            {
                write(dir, name, wav());
            }
        }
        if let Some(design) = &self.design {
            write(dir, "app.forma", design);
            for src in design.split("svg \"").skip(1) {
                write(
                    &dir.join("assets"),
                    src.split('"').next().unwrap(),
                    ICON_SVG,
                );
            }
        } else {
            let _ = std::fs::remove_file(dir.join("app.forma"));
        }
    }
}
