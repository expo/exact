//! `theme`: the app's own colours, one `name="colour"` line an entry
//! (LLP 1095 D4). The values are checked where they lower.

use super::*;

impl Parser<'_> {
    fn adjacent_theme_digits(&self) -> bool {
        let Some([name, minus, digits]) = self.tokens.get(self.pos..self.pos + 3) else {
            return false;
        };
        matches!(digits.kind, TokenKind::Number(_))
            && name.span.line == digits.span.line
            && name.span.end_col == minus.span.col
            && minus.span.end_col == digits.span.col
    }

    /// The file's one `theme` block.
    pub(super) fn theme(&mut self, file: &mut File) -> R<()> {
        let span = self.expect_word("theme")?;
        self.eat_block_colon_newline()?;
        let entries = self.required_block(span, "theme", |p| {
            let (name, at) = match (p.peek_kind().clone(), p.peek2().clone()) {
                (TokenKind::Ident(n), TokenKind::Punct("=")) => (n, p.next().span),
                (TokenKind::Ident(n), TokenKind::Punct("-")) if p.adjacent_theme_digits() => {
                    let digits = p.number_spelling(p.tokens[p.pos+2].span);
                    return p.err("syntax-theme-entry",format!("In `{n}-{digits}`, the hyphen reads as subtraction. A hyphen in an inline theme name must precede a letter. Try `{n}{digits}`."));
                }
                (other, _) => {
                    return p.err(
                        "syntax-theme-entry",
                        format!(
                            "a theme line is `name=\"colour\"`: `brand=\"#c8102e\"`, `card=\"secondary-grouped-background\"`; found {}",
                            describe(&other)
                        ),
                    )
                }
            };
            p.next();
            let value = p.expr()?;
            if !matches!(value, Expr::Str(..)) {
                return Err(SyntaxError {
                    id: "syntax-theme-entry",
                    message: format!("`{name}` in `theme` is a string literal, a colour as a row writes one: `{name}=\"light-dark(#d0e2f7, #27394f)\"`"),
                    span: value.span(),
                });
            }
            p.newline()?;
            Ok(Attr {
                name: name.into_owned(),
                value,
                span: at,
                written: true,
            })
        })?;
        for (i, entry) in entries.iter().enumerate() {
            if let Some(first) = entries[..i].iter().find(|e| e.name == entry.name) {
                return duplicate("theme entry", &entry.name, entry.span, first.span);
            }
        }
        if let Some(first) = &file.theme {
            return duplicate("theme", "theme", span, first.span);
        }
        file.theme = Some(ThemeDecl { entries, span });
        Ok(())
    }
}
