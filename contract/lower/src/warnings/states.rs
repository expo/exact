//! `lower-state-dead`: a node's own `:disabled` part without a local or inherited condition, or its
//! own `:checked` where it writes none of `checked`, `aria-checked`, `aria-selected` and
//! `aria-pressed`, or its own `:active` where it has no `press` and is no pressable link
//! (`link` or `button` with an `href`), which the host's press needs: the state never holds,
//! so its rows never show. A bound expression counts as written. A class's part is not
//! judged: a shared style's `:disabled` on a node that is never disabled is the ordinary
//! case.

use crate::{fieldset, LowerError};
use contract_syntax::state::state_of;
use contract_syntax::Node;

/// What each state reads.
const READS: [(&str, &[&str]); 3] = [
    ("disabled", &["disabled"]),
    (
        "checked",
        &["checked", "aria-checked", "aria-selected", "aria-pressed"],
    ),
    ("active", &["press"]),
];

/// Every node's own state part that its node never meets.
pub(super) fn dead(view: &[Node], out: &mut Vec<LowerError>) {
    let mut stack: Vec<_> = view.iter().map(|n| (n, false)).collect();
    while let Some((node, grouped)) = stack.pop() {
        match node {
            Node::Element {
                tag,
                attrs,
                children,
                ..
            } => {
                for (state, reads) in READS {
                    if grouped && state == "disabled" && fieldset::control(tag) {
                        continue;
                    }
                    // A pointer can change its cursor even when the node has no press action.
                    let part = attrs.iter().find(|a| {
                        state_of(&a.name).is_some_and(|(s, row)| {
                            s == state && (s != "active" || row != "cursor")
                        })
                    });
                    // A pressable link (`link`, `button`) with an `href` (bound, or a literal URL)
                    // is pressed as CSS's `:active` holds on it; a `text` link is never pressed.
                    let link = state == "active"
                        && matches!(tag.as_str(), "link" | "button")
                        && attrs.iter().any(|a| {
                            a.name == "href" && !matches!(&a.value, contract_syntax::Expr::Str(u, _) if u.is_empty())
                        });
                    if let Some(part) = part.filter(|_| {
                        !link && !attrs.iter().any(|a| reads.contains(&a.name.as_str()))
                    }) {
                        out.push(LowerError {
                            id: "lower-state-dead",
                            message: format!(
                                "`:{state}` never holds here: the node writes no {}, so its rows never show (LLP 1121 D8)",
                                reads.iter().map(|r| format!("`{r}`")).collect::<Vec<_>>().join(" or ")
                            ),
                            span: part.span,
                        });
                    }
                }
                let group = tag == "fieldset" && attrs.iter().any(|a| a.name == "disabled");
                stack.extend(
                    fieldset::grouped(children, group).map(|(n, inner)| (n, grouped || inner)),
                );
            }
            other => {
                for list in other.child_lists() {
                    stack.extend(list.iter().map(|n| (n, grouped)));
                }
            }
        }
    }
}

#[test]
fn a_group_supplies_disabled_except_in_the_first_legend() {
    let source = r#"component App:
  view:
    fieldset disabled=true:
      legend:
        button "Toggle" appearance="none":
          :disabled:
            opacity=0.5
      button "Save" appearance="none":
        :disabled:
          opacity=0.5
"#;
    let mut warnings = Vec::new();
    dead(
        &contract_syntax::parse(source).unwrap().components[0].view,
        &mut warnings,
    );
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].span.line, 7);
}
