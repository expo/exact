use super::*;
use crate::vocab::PropId;
use exact_core::layout_seam::LayoutKind;
use exact_core::style_ir::StylePropId as P;

fn style(p: P, v: Value) -> (Field, Option<Value>) {
    (Field::Style(p, true), Some(v))
}

fn column(id: PropId, v: Value) -> (Field, Option<Value>) {
    let kind = crate::carried_kind(id as u16).unwrap();
    (Field::Column(id as u16, kind), Some(v))
}

fn spacer_fields(height: f64) -> Vec<(Field, Option<Value>)> {
    vec![
        style(P::WIDTH, Value::str("100%")),
        style(P::SHRINK, Value::Number(0.)),
        style(P::HEIGHT, Value::Number(height)),
        column(PropId::AccessibilityElementsHidden, Value::Bool(true)),
    ]
}

pub(super) fn fields(list: &List, child: Child) -> Vec<(Field, Option<Value>)> {
    let width = style(P::WIDTH, Value::str("100%"));
    let shrink = style(P::SHRINK, Value::Number(0.));
    match child {
        Child::Space(_, height) => spacer_fields(height),
        Child::Row(i) => {
            let mut fields = vec![
                width,
                shrink,
                style(P::DISPLAY, Value::str("flex")),
                style(P::FLEX_DIRECTION, Value::str("column")),
                style(P::MIN_WIDTH, Value::Number(0.)),
                style(P::BOX_SIZING, Value::str("border-box")),
                #[cfg(all(target_os = "ios", exact_list_selection))]
                style(
                    P::PAD_INLINE_START,
                    Value::Number(if list.editing { 44. } else { 0. }),
                ),
                column(PropId::ListItemKey, Value::str(&list.row(i).identity)),
                column(PropId::AccessibilityPosInSet, Value::Number((i + 1) as f64)),
                column(
                    PropId::AccessibilitySetSize,
                    Value::Number(list.len() as f64),
                ),
                (Field::Role, Some(Value::str("listitem"))),
            ];
            if let Some(height) = &list.options.row_height {
                fields.push(style(P::HEIGHT, (**height).clone()));
            }
            fields
        }
    }
}

pub(super) fn view(list: &List, child: Child, mut children: Vec<Node<Value>>) -> Node<Value> {
    // The measuring wrapper is the direct child of the port. Resolve the
    // percentage there once and let the authored row fill that height.
    if list.options.row_height.is_some() {
        for row in &mut children {
            for (field, value) in &mut row.fields {
                if matches!(field, Field::Style(P::HEIGHT, _)) {
                    *value = Some(Value::str("100%"));
                }
            }
        }
    }
    container(list.key(child), fields(list, child), children)
}

/// The space of rows that are not in the scene.
pub(super) fn spacer(key: String, height: f64) -> Node<Value> {
    container(key, spacer_fields(height), Vec::new())
}

fn container(
    key: String,
    fields: Vec<(Field, Option<Value>)>,
    children: Vec<Node<Value>>,
) -> Node<Value> {
    Node {
        row: exact_core_regions::Row {
            key,
            text: None,
            test_id: None,
        },
        declaration: crate::lists::VIEW,
        kind: LayoutKind::Container,
        fields,
        children,
    }
}
