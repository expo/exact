//! `store Name(params):` and `store alias = Name(args)` (LLP 1035.005.004).

use super::*;
use crate::stores::StoreUse;

impl Parser<'_> {
    /// A call through a store can stand above the line that names the store.
    pub(super) fn scan_stores(&mut self) {
        let mut inject = None;
        let mut depth = 0usize;
        for at in 0..self.tokens.len() {
            let word = |n: usize| match self.tokens.get(at + n).map(|t| &t.kind) {
                Some(TokenKind::Ident(w)) => Some(w.as_ref()),
                _ => None,
            };
            let punct = |n: usize, p: &str| matches!(self.tokens.get(at + n).map(|t| &t.kind), Some(TokenKind::Punct(q)) if *q == p);
            match &self.tokens[at].kind {
                TokenKind::Indent => depth += 1,
                TokenKind::Dedent => {
                    depth = depth.saturating_sub(1);
                    inject = inject.filter(|from| depth > *from);
                }
                TokenKind::Ident(w) if w == "inject" && !punct(1, "=") => inject = Some(depth),
                TokenKind::Ident(w) if w == "store" && punct(2, "=") => {
                    if let Some(alias) = word(1) {
                        let alias = alias.to_owned();
                        self.store_aliases.insert(alias);
                    }
                }
                TokenKind::Ident(name) if inject.is_some() && punct(1, ":") => {
                    if word(2).is_some_and(|ty| ty.starts_with(|c: char| c.is_ascii_uppercase())) {
                        let name = name.clone().into_owned();
                        self.store_aliases.insert(name);
                    }
                }
                _ => {}
            }
        }
    }

    /// Whether `name` can be a store here. A members block does not see the component's `store`
    /// lines.
    pub(super) fn reads_store(&self, name: &str) -> bool {
        self.in_block || self.store_aliases.contains(name)
    }

    /// `store alias = Name(args)`.
    pub(super) fn store_line(&mut self, c: &Component, block: bool) -> R<StoreUse> {
        let span = self.bump();
        if block {
            return Err(SyntaxError {
                id: "syntax-members-section",
                message:
                    "write the `store` line in the component's own body, beside its `members` line"
                        .into(),
                span,
            });
        }
        let alias = self.named_ident(span)?;
        self.expect_punct("=")?;
        let named = self.peek().span;
        let store = self.source_ident(span)?;
        self.expect_punct("(")?;
        let args = self.call_args()?;
        self.newline()?;
        Ok(StoreUse {
            alias,
            store,
            args,
            at: crate::members::Splice::after(c),
            named,
            span,
        })
    }

    /// Why the line that begins with `word` cannot stand in a store.
    pub(super) fn store_section(&self, word: &str) -> Option<SyntaxError> {
        let instead = match word {
            "state" | "derive" | "query" | "resource" | "mutation" | "action" | "members"
            // Refused once the members of every file are together.
            | "task" | "sequence" => return None,
            "view" | "fragment" | "chrome" | "parts" => {
                "Write a component that takes the store with `inject:`"
            }
            "props" | "in" | "params" => {
                "Write its inputs in parentheses after its name, as in `store Order(id: string):`"
            }
            "event" | "slot" | "bind" => "Write it in the component that reads the store",
            "inject" => "Pass the value as an argument where the store is made",
            "provide" => "Provide the store from the component that owns it",
            "store" => "Write both `store` lines in the component that owns them",
            "tool" => "Write the tool in the root component and call the store's action",
            "requires" | "always" | "after" | "never" => {
                "Write the condition in the component that owns the store"
            }
            _ => return None,
        };
        Some(SyntaxError {
            id: "syntax-store-member",
            message: format!("a store cannot have `{word}`. {instead}"),
            span: self.peek().span,
        })
    }

    /// Refuse a statement or clause that changes a store's member from outside it.
    pub(super) fn not_of_a_store(&self, alias: &str, word: &str) -> R<()> {
        if !self.store_aliases.contains(alias) || !self.at_punct(".") {
            return Ok(());
        }
        let TokenKind::Ident(member) = self.peek2() else {
            return Ok(());
        };
        Err(crate::stores::outside(
            &format!("{word} {alias}.{member}"),
            alias,
            self.peek().span,
        ))
    }

    /// The name that `alias.member(…)` calls, in an action.
    pub(super) fn store_call(&mut self, alias: &str) -> R<String> {
        self.bump();
        let (member, span) = self.ident()?;
        if self.at_punct("=") {
            let written = format!("{alias}.{member} = …");
            return Err(crate::stores::outside(&written, alias, span));
        }
        self.store_called = true;
        Ok(format!("{alias}.{member}"))
    }

    /// Record each `api` that a store could be taken for.
    pub(super) fn store_names_taken(&self, file: &mut File) {
        if self.store_called {
            file.names.vnext_mut().store_calls = true;
        }
        let Some(vnext) = file.names.vnext() else {
            return;
        };
        let taken: std::collections::BTreeSet<_> = (vnext.api_aliases.keys())
            .map(|(api, _)| api)
            .filter(|api| self.store_aliases.contains(*api))
            .cloned()
            .collect();
        for c in &mut file.components {
            c.stores.apis = taken.iter().cloned().collect();
        }
    }
}
