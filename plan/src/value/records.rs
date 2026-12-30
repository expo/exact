use super::{FieldsRange, Items, Plan, TypeKind, Value};

const MAX_FIELDS: usize = 128;

#[derive(Clone, Copy)]
enum Spec {
    Num,
    Bool,
    Str,
    OptNum,
    OptBool,
    OptStr,
    Other,
}

impl Value {
    const BATCH: usize = 16;

    pub(super) fn record_list(
        plan: &Plan,
        fields: FieldsRange,
        finite: bool,
        items: &[Value],
    ) -> bool {
        // A single batch already looks up each column only once.
        let mut prepared = [Spec::Other; MAX_FIELDS];
        let specs = if items.len() > Self::BATCH && fields.len as usize <= MAX_FIELDS {
            let specs = &mut prepared[..fields.len as usize];
            for (dst, f) in specs.iter_mut().zip(fields.iter()) {
                let ty = plan.type_(plan.field(f).ty);
                *dst = match ty.kind {
                    TypeKind::Number => Spec::Num,
                    TypeKind::Bool => Spec::Bool,
                    TypeKind::String if ty.fields.is_empty() => Spec::Str,
                    TypeKind::Option => match ty.elem.map(|e| plan.type_(e)) {
                        Some(t) if t.kind == TypeKind::Number => Spec::OptNum,
                        Some(t) if t.kind == TypeKind::Bool => Spec::OptBool,
                        Some(t) if t.kind == TypeKind::String && t.fields.is_empty() => {
                            Spec::OptStr
                        }
                        _ => Spec::Other,
                    },
                    _ => Spec::Other,
                };
            }
            &*specs
        } else {
            &[]
        };
        items
            .chunks(Self::BATCH)
            .all(|batch| Self::records(plan, fields, finite, specs, batch.iter()))
    }

    // Check a column at a time so nested records share the same field lookups
    // as their parents. Blocking by row count bounds scratch space at any width.
    fn records<'a>(
        plan: &Plan,
        fields: FieldsRange,
        finite: bool,
        specs: &[Spec],
        batch: impl Iterator<Item = &'a Value>,
    ) -> bool {
        let mut rows: [&[Value]; Self::BATCH] = [&[]; Self::BATCH];
        let mut len = 0;
        for v in batch {
            let Value::Record(row) = v else { return false };
            if row.len() != fields.len as usize {
                return false;
            }
            rows[len] = row;
            len += 1;
        }
        Self::columns(plan, fields, finite, specs, &rows[..len])
    }

    fn columns(
        plan: &Plan,
        fields: FieldsRange,
        finite: bool,
        specs: &[Spec],
        rows: &[&[Value]],
    ) -> bool {
        fields.iter().enumerate().all(|(i, f)| {
            let mut column = rows.iter().map(|row| &row[i]);
            match specs.get(i) {
                Some(Spec::Num) => {
                    return column
                        .all(|v| matches!(v, Value::Number(n) if !finite || n.is_finite()));
                }
                Some(Spec::Bool) => return column.all(|v| matches!(v, Value::Bool(_))),
                Some(Spec::Str) => return column.all(Value::is_str),
                Some(spec @ (Spec::OptNum | Spec::OptBool | Spec::OptStr)) => {
                    return column.all(|v| match v {
                        Value::Option(None) => true,
                        Value::Option(Some(x)) => match (spec, &**x) {
                            (Spec::OptNum, Value::Number(n)) => !finite || n.is_finite(),
                            (Spec::OptBool, Value::Bool(_)) => true,
                            (Spec::OptStr, x) => x.is_str(),
                            _ => false,
                        },
                        _ => false,
                    });
                }
                Some(Spec::Other) | None => {}
            }
            let id = plan.field(f).ty;
            let ty = plan.type_(id);
            match ty.kind {
                TypeKind::Number => {
                    column.all(|v| matches!(v, Value::Number(n) if !finite || n.is_finite()))
                }
                TypeKind::Bool => column.all(|v| matches!(v, Value::Bool(_))),
                TypeKind::String => {
                    column.all(|v| v.is_str() && v.conforms_string(plan, ty.fields))
                }
                TypeKind::Record => Self::records(plan, ty.fields, finite, &[], column),
                TypeKind::List => {
                    // Consecutive rows can share a whole list. The column fixes the
                    // type, including the bound, and the batch keeps each list live.
                    let mut last = None;
                    column.all(|v| {
                        let Value::List(items) = v else { return false };
                        if last.is_some_and(|prior| Items::ptr_eq(prior, items)) {
                            return true;
                        }
                        last = Some(items);
                        v.conforms_finite(plan, id, finite)
                    })
                }
                TypeKind::Option => {
                    let elem = ty.elem.map(|e| plan.type_(e));
                    column.all(|v| match v {
                        Value::Option(None) => true,
                        Value::Option(Some(v)) => match &elem {
                            Some(t) if t.kind == TypeKind::Number => {
                                matches!(&**v, Value::Number(n) if !finite || n.is_finite())
                            }
                            Some(t) if t.kind == TypeKind::Bool => matches!(&**v, Value::Bool(_)),
                            Some(t) if t.kind == TypeKind::String => {
                                v.is_str() && v.conforms_string(plan, t.fields)
                            }
                            _ => ty.elem.is_some_and(|e| v.conforms_finite(plan, e, finite)),
                        },
                        _ => false,
                    })
                }
                _ => column.all(|v| v.conforms_finite(plan, id, finite)),
            }
        })
    }
}
