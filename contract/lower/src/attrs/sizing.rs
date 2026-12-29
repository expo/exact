use super::{err, result_arms, Attr, Expr, LowerError};
use exact_kernel_style::{ControlSize, NodeType};

const SIZE: &str = "-exact-control-size";

fn container(tag: &str) -> bool {
    crate::tags::tag(tag).is_some_and(|t| {
        matches!(
            t.node_type,
            NodeType::View | NodeType::List | NodeType::ScrollView
        )
    })
}

fn word(name: &str) -> Option<ControlSize> {
    ControlSize::from_name(if name == "regular" { "medium" } else { name })
}

fn range(a: &Attr) -> Result<Option<(usize, usize)>, LowerError> {
    let Expr::Str(text, _) = &a.value else {
        return Ok(None);
    };
    let mut parts = text.split_ascii_whitespace();
    let first = parts.next();
    let Some(end) = parts.next() else {
        return Ok(None);
    };
    if let (Some(lo), Some(hi), None) = (first.and_then(word), word(end), parts.next()) {
        if lo as usize <= hi as usize {
            return Ok(Some((lo as usize, hi as usize)));
        }
    }
    err(
        "lower-button-style-attr",
        "Write two sizes in increasing order for `-exact-control-size`, such as \"small regular\".",
        a.span,
    )
}

fn clamp(a: &Attr, parent: Option<&Attr>, (lo, hi): (usize, usize)) -> Result<Attr, LowerError> {
    let mut size = a.clone();
    size.value = parent.map_or_else(
        || Expr::Str(ControlSize::default().name().into(), a.span),
        |p| p.value.clone(),
    );
    // Each result stays a literal so the host can prepare just the reachable metrics.
    result_arms(&mut size.value, false, &mut |value| {
        if let Expr::Str(name, _) = value {
            if let Some(s) = word(name) {
                *name = ControlSize::ALL[(s as usize).clamp(lo, hi)].name().into();
                return Ok(());
            }
        }
        err("lower-button-style-attr", "To clamp `-exact-control-size`, write the enclosing size as a literal or a choice between literal sizes.", a.span)
    })?;
    Ok(size)
}

fn sized(a: &Attr) -> bool {
    a.written && a.name == SIZE
}

fn inherited(frames: &[Vec<Attr>]) -> Option<&Attr> {
    frames.iter().flatten().rev().find(|a| sized(a))
}

fn default_size(attrs: &[Attr], frames: &[Vec<Attr>]) -> Result<Option<Attr>, LowerError> {
    let Some(size) = attrs.iter().rfind(|a| sized(a)) else {
        return Ok(None);
    };
    Ok(Some(match range(size)? {
        Some(bounds) => clamp(size, inherited(frames), bounds)?,
        None => {
            // A container may have no controls, or every control may override it.
            for value in crate::components_frames::style_results(&size.value) {
                if matches!(value, Expr::Str(name, _) if word(name).is_none())
                    || matches!(value, Expr::Bool(..) | Expr::Number(..))
                {
                    return err(
                        "lower-attr-value",
                        "Use mini, small, regular, large or extra-large for `-exact-control-size`, or a pair such as \"small regular\".",
                        value.span(),
                    );
                }
            }
            size.clone()
        }
    }))
}

impl crate::Lowerer<'_> {
    /// Use the same context when declaring a shared body and when lowering its call.
    pub(crate) fn size_context(&self, tag: &str, attrs: &[Attr], frames: &mut Vec<Vec<Attr>>) {
        if !container(tag) {
            return;
        }
        let class;
        let rows = if attrs.iter().any(sized) {
            attrs
        } else if let Ok(Some((_, rows))) = self.class_rows(attrs) {
            class = rows;
            &class
        } else {
            return;
        };
        // Element lowering reports a malformed declaration at its source.
        if let Ok(Some(size)) = default_size(rows, frames) {
            frames.push(vec![size]);
        }
    }
}

/// Keep the binding on the control so measurement and presentation see the same closed choices.
pub(crate) fn apply(
    tag: &str,
    button: bool,
    attrs: &mut std::borrow::Cow<'_, [Attr]>,
    class_len: &mut usize,
    frames: &[Vec<Attr>],
) -> Result<Option<Box<Attr>>, LowerError> {
    if attrs.iter().any(sized) && container(tag) {
        let Some(size) = default_size(attrs, frames)? else {
            return Ok(None);
        };
        *class_len -= attrs.iter().take(*class_len).filter(|a| sized(a)).count();
        attrs.to_mut().retain(|a| !sized(a));
        return Ok(Some(Box::new(size)));
    }
    if button || crate::controls::sized_input(tag, attrs) {
        if let Some(i) = attrs.iter().rposition(sized) {
            if let Some(bounds) = range(&attrs[i])? {
                let size = clamp(&attrs[i], inherited(frames), bounds)?;
                attrs.to_mut()[i] = size;
            }
        } else if let Some(size) = inherited(frames) {
            let menu = !contract_syntax::select_multiple(tag, attrs)
                && crate::menu_rows::literal(attrs, "appearance") != Some("-exact-wheel");
            if tag != "select" || menu {
                attrs.to_mut().push(size.clone());
            }
        }
    }
    Ok(None)
}
