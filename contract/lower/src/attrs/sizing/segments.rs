//! Check the same plain buttons that the Apple presenters can join. Only the
//! mounted group knows its final frames and the selection of a bound choice.
use super::{known_size, plain_segment, sized, Attr, Expr, LowerError, Node};
use crate::{err, menu_rows::literal, Lowerer};
use contract_syntax::Span;

fn refuse<T>(span: Span, why: impl std::fmt::Display) -> Result<T, LowerError> {
    err(
        "lower-appearance",
        format!(
            "This row requires `segmented-control`, but {why}. For separate buttons, remove `requires`."
        ),
        span,
    )
}

fn incompatible(a: &Attr, button: bool) -> bool {
    if !plain_segment(a) {
        return true;
    }
    match a.name.as_str() {
        "flex-direction" if !button => {
            !matches!(&a.value, Expr::Str(v, _) if v == "row" || v == "row-reverse")
        }
        "aria-orientation" => !matches!(&a.value, Expr::Str(v, _) if v == "horizontal"),
        "display" => !matches!(&a.value, Expr::Str(v, _) if v == "flex"),
        "pointer-events" => matches!(&a.value, Expr::Str(v, _) if v == "none"),
        "press" => !button,
        "position" if button => {
            matches!(&a.value, Expr::Str(v, _) if v == "absolute" || v == "fixed")
        }
        "visibility" => matches!(&a.value, Expr::Str(v, _) if v == "hidden"),
        "keyup" => true,
        "margin"
        | "margin-left"
        | "margin-right"
        | "margin-inline"
        | "margin-inline-start"
        | "margin-inline-end"
            if button =>
        {
            !matches!(a.value, Expr::Number(0., _))
        }
        "width" | "height" => matches!(a.value, Expr::Number(0., _)),
        _ => button && super::own_face(a),
    }
}

impl Lowerer<'_> {
    pub(crate) fn require_segments(
        &self,
        row: &Node,
        attrs: &[Attr],
        size: Option<&Attr>,
        at: Span,
    ) -> Result<(), LowerError> {
        let target = self.cx.named_host.or(self.cx.shortcut_platform);
        if let Some(host) = target.filter(|host| !matches!(*host, "ios" | "macos")) {
            return refuse(
                at,
                format!("`{host}` has no native segmented control. Target iOS or macOS"),
            );
        }
        if self.cx.drawn_controls {
            return refuse(
                at,
                "the uniform renderer draws its own buttons. Use the platform renderer",
            );
        }
        let Node::Element {
            tag,
            children,
            span,
            ..
        } = row
        else {
            unreachable!()
        };
        if tag != "row" || literal(attrs, "role") != Some("radiogroup") {
            return refuse(at, "it needs a `row` with `role=\"radiogroup\"`");
        }
        // A painted radio implies appearance=none at the row's span. Point to the paint.
        if let Some(a) = attrs
            .iter()
            .find(|a| a.span != *span && incompatible(a, false))
        {
            return refuse(
                a.span,
                format!("`{}` prevents one plain horizontal row", a.name),
            );
        }
        // A shared component body leaves a call here. Check the buttons at
        // each expanded call site with the props supplied by its caller.
        if Node::walk(children).any(|n| matches!(n, Node::Use { .. })) {
            let mut expanded = Node::walk(self.reveal_view)
                .filter_map(|n| match n {
                    Node::Element {
                        span: here,
                        children,
                        ..
                    } if here == span => Some(children),
                    _ => None,
                })
                .peekable();
            if expanded.peek().is_some() {
                return expanded.try_for_each(|buttons| self.require_radios(buttons, size, at));
            }
        }
        self.require_radios(children, size, at)
    }

    fn require_radios(
        &self,
        children: &[Node],
        size: Option<&Attr>,
        at: Span,
    ) -> Result<(), LowerError> {
        let parent = size.or_else(|| super::inherited(&self.inherited_styles));
        let frames = [parent.into_iter().cloned().collect()];
        let mut common = None;
        let mut height = None;
        let mut selected = false;
        let mut dynamic = children.iter().any(|n| !matches!(n, Node::Element { .. }));
        let mut button = |node: &Node| {
            let Node::Element {
                tag,
                attrs,
                children: face,
                span,
                ..
            } = node
            else {
                return refuse(node.span(), "put the radio buttons directly in the row");
            };
            let span = *span;
            if tag != "button" {
                return refuse(
                    span,
                    format!("a `{tag}` stands where a radio button belongs"),
                );
            }
            let mut rows = self
                .class_rows(attrs)?
                .map(|(_, rows)| rows)
                .unwrap_or_default();
            rows.extend_from_slice(attrs);
            let get = |name: &str| rows.iter().rfind(|a| a.name == name);
            if literal(&rows, "role") != Some("radio") {
                return refuse(
                    get("role").map_or(span, |a| a.span),
                    "each button needs `role=\"radio\"`",
                );
            }
            if let Some(a) = rows.iter().find(|a| incompatible(a, true)) {
                return refuse(a.span, format!("`{}` prevents a plain segment", a.name));
            }
            if let Err(e) = self.check_native_button(&rows, face, span) {
                return refuse(e.span, e.message);
            }
            if crate::controls::face_counts(self, face, false)? != [(1, 0)] {
                return refuse(span, "each button needs one text label");
            }
            if self.cx.named_host == Some("macos") {
                if let (Some(label), [Node::Element { positional, .. }]) =
                    (get("aria-label"), face.as_slice())
                {
                    if matches!((&label.value, positional.first()), (Expr::Str(name, _), Some(Expr::Str(title, _))) if name != title)
                    {
                        return refuse(
                            label.span,
                            "AppKit needs the button’s `aria-label` to match its title",
                        );
                    }
                }
            }
            if let Some(a) = get("height") {
                if let Expr::Number(points, _) = a.value {
                    if *height.get_or_insert(points) != points {
                        return refuse(a.span, "the buttons need the same height");
                    }
                }
            }
            let Some(checked) = get("aria-checked") else {
                return refuse(span, "each radio needs `aria-checked`");
            };
            match checked.value {
                Expr::Bool(true, _) if selected && !dynamic => {
                    return refuse(checked.span, "the group needs a single selection")
                }
                Expr::Bool(true, _) => selected = true,
                Expr::Bool(false, _) => {}
                _ => dynamic = true,
            }
            let own = rows.iter().rfind(|a| sized(a));
            let size = self.resolved_size("button", own, &frames)?;
            if let Some(size) = known_size(size.as_ref()) {
                let (first, source) = *common.get_or_insert((size, own.map(|a| a.span)));
                if first != size {
                    return refuse(
                        own.map(|a| a.span).or(source).unwrap_or(span),
                        "its buttons have different sizes. Set one `-exact-control-size` on the row",
                    );
                }
            }
            Ok(())
        };
        let count = super::count_segments(children, &mut button)?;
        if count < 2 {
            return refuse(at, "the group needs at least two radio buttons");
        }
        if !selected && !dynamic {
            return refuse(
                at,
                "the group needs one selection. Set one `aria-checked` to true",
            );
        }
        Ok(())
    }
}
