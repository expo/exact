//! Test steps that fail a request or a call.

use super::*;
use crate::{CallFailure, FetchFailure};

impl Parser<'_> {
    pub(super) fn fault_step(&mut self, word: &str, span: Span) -> R<Step> {
        if word == "fail" && self.at_ident("call") {
            self.next();
            let source = self.launch_str("fail call", "the declared app source's name")?;
            self.expect_word("as")?;
            let kind = self.failure_kind(CallFailure::WORDS, CallFailure::named)?;
            let times = self.fault_count("fail call")?;
            return Ok(Step::FailCall {
                source,
                kind,
                times,
                span,
            });
        }
        if !self.at_ident("fetch") {
            let families = if word == "fail" {
                "`fetch` or `call`"
            } else {
                "`fetch`"
            };
            return self.err("syntax-expected-step", format!("`{word}` takes {families}"));
        }
        self.next();
        let prefix = self.launch_str(
            &format!("{word} fetch"),
            "the URL prefix a fetch starts with",
        )?;
        if word == "pass" {
            return Ok(Step::PassFetch { prefix, span });
        }
        let kind = if self.at_ident("as") {
            self.next();
            Some(self.failure_kind(FetchFailure::WORDS, FetchFailure::named)?)
        } else {
            None
        };
        let times = if kind.is_some() || self.at_ident("times") {
            Some(self.fault_count("fail fetch")?)
        } else {
            None
        };
        Ok(Step::FailFetch {
            prefix,
            kind,
            times,
            span,
        })
    }

    fn failure_kind<T>(&mut self, allowed: &str, named: impl FnOnce(&str) -> Option<T>) -> R<T> {
        let next = self.peek();
        if let TokenKind::Ident(word) = &next.kind {
            if let Some(kind) = named(word) {
                self.next();
                return Ok(kind);
            }
        }
        self.err(
            "syntax-expected-step",
            format!(
                "unknown failure kind {}; choose {allowed}",
                describe(&next.kind)
            ),
        )
    }

    fn fault_count(&mut self, word: &str) -> R<u32> {
        self.expect_word("times")?;
        let n = self.step_number("how many releases fail, a positive whole number")?;
        if n.fract() != 0.0 || !(1.0..=u32::MAX as f64).contains(&n) {
            return self.err(
                "syntax-expected-step",
                format!("`{word} … times` takes a positive whole number"),
            );
        }
        Ok(n as u32)
    }
}
