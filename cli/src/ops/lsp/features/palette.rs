//! The design tokens that a Contract file can name.

use super::*;
use contract_lower::var_tokens::Tokens;
use contract_syntax::{Attr, DesignSource, Expr, ThemeDecl};

/// What declares an app's tokens: its design or its inline `theme`, and the
/// designs of its packages (LLP 1121 D11).
pub(super) struct Palette {
    root: PathBuf,
    design: Option<(PathBuf, Arc<str>)>,
    theme: Option<ThemeDecl>,
    packages: Vec<DesignSource>,
}

pub(super) struct Declaration {
    pub value: String,
    file: PathBuf,
    line: u32,
    col: u32,
}

impl Palette {
    pub fn tokens(&self) -> Tokens {
        let design = self.design.as_ref().map(|(_, text)| text.as_ref());
        Tokens::of(design, &self.packages, self.theme.as_ref())
    }

    /// The declaration the build uses. An app's own token replaces a package's.
    pub fn declaration(
        &self,
        compiler: &mut contract::CompileSession,
        name: &str,
    ) -> Option<Declaration> {
        let theme = self.theme.as_ref().filter(|_| self.design.is_none());
        let named = |entry: &&Attr| entry.name == name;
        if let Some(entry) = theme.and_then(|theme| theme.entries.iter().find(named)) {
            let Expr::Str(value, _) = &entry.value else {
                return None;
            };
            return Some(Declaration {
                value: value.clone(),
                file: self.root.clone(),
                line: entry.span.line,
                col: entry.span.col,
            });
        }
        let own = match &self.design {
            Some((_, text)) => Some((*compiler.parse_design(text).ok()?).clone()),
            None => None,
        };
        let joined = contract_lower::with_package_designs(own, &self.packages)?;
        let token = joined.tokens.into_iter().find(|t| t.name.value == name)?;
        let (file, line) = match contract_lower::package_line(token.name.line) {
            Some((package, line)) => ((&self.packages.get(package)?.path).into(), line),
            None => (self.design.as_ref()?.0.clone(), token.name.line),
        };
        Some(Declaration {
            value: token.value.value,
            file,
            line,
            col: token.name.col,
        })
    }
}

impl Server {
    /// The tokens of the app at `root`, with the packages that `entry` uses.
    pub(super) fn palette(&mut self, root: &Path, entry: &Path) -> Palette {
        let design = self
            .design_path(root)
            .and_then(|path| Some((path.clone(), self.text(&path)?)));
        let theme = self
            .indexed_text(root)
            .and_then(|text| completion::parse(&text)?.theme);
        let mut packages = self
            .compiler
            .source_graph_base(entry)
            .map(|graph| graph.package_designs())
            .unwrap_or_default();
        for package in &mut packages {
            if let Some(path) = canonical(Path::new(&package.path)) {
                if let Some(open) = self.designs.get(&path) {
                    package.text = open.text.to_string();
                }
                package.path = path.display().to_string();
            }
        }
        Palette {
            root: root.to_owned(),
            design,
            theme,
            packages,
        }
    }

    /// Hover text or the declaration's location for the token `name`.
    pub(super) fn token(&mut self, file: &Path, name: &str, show: bool) -> Option<Value> {
        let root = self.root(file);
        let mut palette = self.palette(&root, &root);
        let mut found = palette.declaration(&mut self.compiler, name);
        if found.is_none() && root != file {
            // The app may not use this file yet, and so not its packages.
            palette = self.palette(&root, file);
            found = palette.declaration(&mut self.compiler, name);
        }
        let found = found?;
        if show {
            let kind = palette.tokens().kind(name)?.name();
            return Some(help::hover(format!(
                "token {name}: {kind} = {}",
                found.value
            )));
        }
        let text = self.text(&found.file)?;
        let span = Span::at(found.line, found.col, found.col + name.len() as u32, 0);
        let (start, end) = contract::edits::span_byte_range(&text, span)?;
        Some(json!({"uri":self.uri(&found.file)?,"range":self.range(&text,start,end)}))
    }
}
