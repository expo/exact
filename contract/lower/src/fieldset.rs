//! A disabled group gates its controls. Disabling the container itself on
//! native hosts would also block links and the first legend's controls.

use super::*;
use contract_syntax::BinOp;
use exact_kernel_style::PropId;

pub(super) const GROUP: &str = "$fieldset";

fn control(tag: &str) -> bool {
    matches!(tag, "button" | "input" | "textarea" | "select")
}

pub(super) fn condition(scope: &Scope, span: Span) -> Option<Expr> {
    scope.lookup(GROUP).map(|_| Expr::Ident(GROUP.into(), span))
}

pub(super) fn inherit(tag: &str, attrs: &[Attr], scope: &Scope, span: Span) -> Option<Vec<Attr>> {
    if !control(tag) && tag != "fieldset" {
        return None;
    }
    let group = condition(scope, span)?;
    let own = attrs.iter().rposition(|a| a.name == "disabled");
    if tag == "fieldset" && own.is_none() {
        return None;
    }
    let mut attrs = attrs.to_vec();
    if let Some(i) = own {
        let local = &mut attrs[i].value;
        *local = Expr::Binary(
            BinOp::Or,
            Box::new(group),
            Box::new(local.clone()),
            local.span(),
        );
    } else {
        attrs.push(Attr {
            name: "disabled".into(),
            value: group,
            span,
            written: false,
        });
    }
    Some(attrs)
}

impl Lowerer<'_> {
    pub(super) fn group_scope(
        &mut self,
        scope: &Scope,
        arm: Option<ArmsId>,
        span: Span,
        bindings: &mut Vec<BindingsRow>,
        origins: &mut Option<Vec<sites::Origin>>,
    ) -> Result<Option<Box<Scope>>, LowerError> {
        let Some(i) = bindings
            .iter()
            .position(|b| b.kind == BindingKind::Prop && b.id == PropId::Disabled as u16)
        else {
            return Ok(None);
        };
        let code = bindings.remove(i).expr;
        if let Some(origins) = origins {
            origins.remove(i);
        }
        // Capture at the declaration so a row or local named like the condition
        // inside the group cannot change which value it reads.
        let (index, _) = self.push_unsettled_derive(GROUP.into(), &Ty::Bool, code, arm, span)?;
        let mut inner = Box::new(scope.clone());
        inner.push(vec![(GROUP.into(), Ref::Derive(index), Ty::Bool)]);
        Ok(Some(inner))
    }

    pub(super) fn has_form_controls(&self, children: &[Node]) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        let mut pending = vec![children];
        while let Some(nodes) = pending.pop() {
            for node in Node::walk(nodes) {
                match node {
                    Node::Element { tag, .. } if control(tag) => return true,
                    Node::Use { name, .. } if seen.insert(name) => {
                        if let Some(def) = self
                            .components
                            .defs
                            .values()
                            .find(|d| d.component.name == *name)
                        {
                            pending.push(&def.component.view);
                        }
                    }
                    _ => {}
                }
            }
        }
        false
    }
}

/// The first legend escapes only its own fieldset. Lower it in the outer
/// scope, keeping the sibling order shared by all three slices.
pub(super) fn lower_children(
    children: &[Node],
    outer: &Scope,
    group: Option<&Scope>,
    mut lower: impl FnMut(&[Node], &Scope) -> Result<(), LowerError>,
) -> Result<(), LowerError> {
    fn legend(node: &Node) -> bool {
        match node {
            Node::Element { tag, .. } => tag == "legend",
            Node::Use { .. } => false,
            _ => node.children().any(legend),
        }
    }
    let Some(inner) = group else {
        return lower(children, outer);
    };
    let Some(i) = children.iter().position(legend) else {
        return lower(children, inner);
    };
    if !matches!(children[i], Node::Element { .. }) {
        return err(
            "lower-attr-tag",
            "Put the first `legend` directly under `fieldset`. Move the condition or loop inside `legend`.",
            children[i].span(),
        );
    }
    lower(&children[..i], inner)?;
    lower(&children[i..=i], outer)?;
    lower(&children[i + 1..], inner)
}
