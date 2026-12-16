//! Finite field alternatives and partially known credential-field text.
use super::{
    constant, entry, fold_function, known, lower_checked, Code, Condition, Entry, Plan, Scope,
    Stdlib, Value,
};
use std::{collections::BTreeMap, rc::Rc};

const LIMIT: u8 = 64;

// Printed bytes one credential probe may build. Nested choices over a generated list can double the printed text at
// each level (a large generated form never finished); an unproved field stays a credential field.
const BUDGET: usize = 16 << 20;
pub(super) fn reset() {
    SPENT.with(|spent| spent.set(0));
}

pub(super) const EXHAUSTED: &str = "credential alternatives exceeded their work budget";
thread_local! { static SPENT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

pub(super) fn spend(bytes: usize) -> bool {
    SPENT.with(|spent| {
        spent.set(spent.get().saturating_add(bytes));
        spent.get() <= BUDGET
    })
}

#[derive(Clone, Copy, Default)]
pub(super) struct Evidence {
    leaves: u8,
    pub(super) literal: bool,
}

impl Evidence {
    fn count(self) -> u8 {
        self.leaves.max(1)
    }

    fn exceeded(self) -> bool {
        self.leaves > LIMIT
    }
}

pub(super) fn choice(
    mut printed: Entry,
    choice: (Condition, Entry, Entry),
    bounded: bool,
) -> Entry {
    if bounded {
        let (condition, yes, no) = &choice;
        printed.credential = match condition.taken {
            Some(true) => yes.credential,
            Some(false) => no.credential,
            None => Evidence {
                leaves: (yes.credential.count() + no.credential.count()).min(LIMIT + 1),
                literal: yes.credential.literal || no.credential.literal,
            },
        };
    }
    if !printed.credential.exceeded() {
        printed.choice = Some(Rc::new(choice));
    }
    printed
}

pub(crate) fn matches(plan: &Plan, code: Code, scope: &Scope, test: fn(&str) -> bool) -> bool {
    fn visit(value: &Entry, test: &impl Fn(&str) -> bool) -> bool {
        match value.choice.as_deref() {
            Some((test_branch, yes, no)) => match test_branch.taken {
                Some(true) => visit(yes, test),
                Some(false) => visit(no, test),
                None => visit(yes, test) || visit(no, test),
            },
            None => {
                value
                    .value
                    .as_ref()
                    .and_then(Value::as_str)
                    .is_some_and(test)
                    || value
                        .fragments
                        .as_ref()
                        .is_some_and(|parts| parts.iter().any(|part| test(part)))
            }
        }
    }
    let mut scope = scope.clone();
    scope.alternatives = true;
    scope.credential_alternatives = Some(test);
    scope.budgeted = true;
    SPENT.with(|spent| spent.set(0));
    match lower_checked(plan, code, &scope, None, &mut false, None) {
        Ok(value) if value.credential.exceeded() => value.credential.literal,
        Ok(value) => visit(&value, &test),
        Err(error) => error.to_string() == EXHAUSTED,
    }
}

fn beyond_limit(literal: bool) -> Entry {
    Entry {
        credential: Evidence {
            leaves: LIMIT + 1,
            literal,
        },
        ..Entry::default()
    }
}

fn known_value(value: Value) -> Option<Entry> {
    match &value {
        Value::Record(fields) | Value::List(fields) => {
            let fields = fields
                .iter()
                .cloned()
                .map(|field| known_value(field).map(|field| field.js))
                .collect::<Option<Vec<_>>>()?;
            let mut result = entry(format!("[{}]", fields.join(",")), false);
            result.value = Some(value);
            Some(result)
        }
        _ => known(value),
    }
}

// Expanding an operation preserves repeated choices over the same condition.
fn lift(args: &[&Entry], literal: bool, leaf: impl Fn(&[&Entry]) -> Option<Entry>) -> Entry {
    fn visit<'a>(
        args: &[&'a Entry],
        path: &mut BTreeMap<&'a str, bool>,
        remaining: &mut u8,
        leaf: &impl Fn(&[&Entry]) -> Option<Entry>,
    ) -> Result<Entry, ()> {
        let args = args
            .iter()
            .copied()
            .map(|mut value| {
                while let Some((condition, yes, no)) = value.choice.as_deref() {
                    match condition
                        .taken
                        .or_else(|| path.get(condition.key()).copied())
                    {
                        Some(true) => value = yes,
                        Some(false) => value = no,
                        None => break,
                    }
                }
                value
            })
            .collect::<Vec<_>>();
        let Some((condition, ..)) = args.iter().find_map(|value| value.choice.as_deref()) else {
            *remaining = remaining.checked_sub(1).ok_or(())?;
            return Ok(leaf(&args).unwrap_or_default());
        };
        let mut branch = |taken| {
            path.insert(condition.key(), taken);
            let result = visit(&args, path, remaining, leaf);
            path.remove(condition.key());
            result
        };
        let yes = branch(true)?;
        let no = branch(false)?;
        Ok(choice(Entry::default(), (condition.clone(), yes, no), true))
    }
    if args.iter().any(|arg| arg.credential.exceeded()) {
        return beyond_limit(literal);
    }
    let mut remaining = LIMIT;
    match visit(args, &mut BTreeMap::new(), &mut remaining, &leaf) {
        Ok(mut value) => {
            value.credential.literal = literal;
            value
        }
        Err(()) => beyond_limit(literal),
    }
}

pub(super) fn concat(left: &Entry, right: &Entry) -> Entry {
    let literal = left.credential.literal || right.credential.literal;
    lift(&[left, right], literal, |parts| {
        let text = |part: &Entry| {
            part.value
                .as_ref()
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        if let (Some(left), Some(right)) = (text(parts[0]), text(parts[1])) {
            return known(Value::str(&(left + &right)));
        }
        let mut fragments = Vec::new();
        for part in parts {
            fragments.extend(text(part));
            if let Some(parts) = &part.fragments {
                fragments.extend(parts.iter().cloned());
            }
        }
        Some(Entry {
            fragments: (!fragments.is_empty()).then(|| Rc::new(fragments)),
            ..Entry::default()
        })
    })
}

pub(super) fn field(record: &Entry, index: usize) -> Entry {
    lift(&[record], false, |parts| match parts[0].value.as_ref()? {
        Value::Record(fields) => known_value(fields.get(index)?.clone()),
        _ => None,
    })
}

pub(super) fn call(plan: &Plan, id: u32, stack: &[Entry]) -> Option<Entry> {
    let function = Stdlib::from_wire(id as u8)?;
    let args = &stack[stack.len().checked_sub(function.arity())?..];
    let args = args.iter().collect::<Vec<_>>();
    Some(lift(&args, false, |parts| {
        let values = parts
            .iter()
            .map(|part| part.value.clone())
            .collect::<Option<Vec<_>>>()?;
        known_value(fold_function(plan, function, &values)?)
    }))
}

pub(super) fn attach(printed: Entry, known: Entry) -> Entry {
    Entry {
        value: known.value.or(printed.value),
        choice: known.choice.or(printed.choice),
        fragments: known.fragments.or(printed.fragments),
        credential: known.credential,
        ..printed
    }
}

pub(super) fn item_alternatives(
    plan: &Plan,
    scope: &Scope,
    depth: u64,
    item: &Entry,
) -> Option<Entry> {
    let region = plan.region(scope.frame_region(depth)?);
    let mut outer = scope.clone();
    outer.shift += depth as u32 + 1;
    let Value::List(items) = constant(plan, region.subject, &outer)? else {
        return None;
    };
    let bounded = scope.credential_alternatives.is_some();
    if bounded && items.len() > LIMIT as usize {
        return Some(beyond_limit(false));
    }
    let known = if bounded { known_value } else { known };
    let mut values = items.iter().cloned().map(known);
    let mut result = values.next()??;
    for value in values {
        let yes = value?;
        let condition = format!("({}==={})", item.js, yes.js);
        let printed = entry(format!("({condition}?{}:{})", yes.js, result.js), true);
        let condition = Condition {
            js: condition,
            key: None,
            taken: None,
        };
        result = choice(printed, (condition, yes, result), bounded);
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternative_expansion_stops_before_building_the_next_leaf() {
        for (width, expected, exceeded) in [(2, 4, false), (6, 64, false), (18, 64, true)] {
            let args: Vec<_> = (0..width)
                .map(|index| {
                    let condition = Condition {
                        js: format!("flag{index}"),
                        key: None,
                        taken: None,
                    };
                    choice(
                        Entry::default(),
                        (condition, Entry::default(), Entry::default()),
                        true,
                    )
                })
                .collect();
            let args: Vec<_> = args.iter().collect();
            let leaves = std::cell::Cell::new(0);
            let result = lift(&args, false, |_| {
                leaves.set(leaves.get() + 1);
                Some(Entry::default())
            });
            assert_eq!(leaves.get(), expected);
            assert_eq!(result.credential.exceeded(), exceeded);
            eprintln!("{width} choices built {} alternatives", leaves.get());
        }
    }

    #[test]
    fn nested_choices_exhaust_credential_budget_and_stay_conservative() {
        // 24 conditional joins each double the printed JS text of local 0, exhausting BUDGET.
        use exact_plan::{asm::Asm, builder::PlanBuilder, Opcode, SlotsId};
        let compiled = contract::compile(
            r#"component App:
  state flag = false
  state seed = "a"
  action toggle:
    flag = !flag
    seed = "b"
  view:
    button press=toggle:
      text (flag ? seed : "a")
"#,
        )
        .unwrap();
        let mut builder = PlanBuilder::from_plan(compiled);
        let mut body = Asm::new();
        let flag = SlotsId(0);
        let seed = SlotsId(1);
        let a = builder.str("a");
        let b = builder.str("b");
        body.load_slot(seed).bind_local();
        for level in 0u16..24 {
            let other = body.label();
            let done = body.label();
            body.load_slot(flag)
                .jump_if_false(other)
                .load_local(level)
                .str(a)
                .simple(Opcode::Concat)
                .jump(done)
                .place(other)
                .load_local(level)
                .str(b)
                .simple(Opcode::Concat)
                .place(done)
                .bind_local();
        }
        body.load_local(24);
        let code = builder.code(body);
        let plan_raw = builder.finish().unwrap();
        let plan = Plan::new(&plan_raw);
        let scope = Scope::default();
        let mut probe_scope = scope.clone();
        probe_scope.alternatives = true;
        probe_scope.budgeted = true;
        reset();
        let err = match lower_checked(&plan, code, &probe_scope, None, &mut false, None) {
            Ok(_) => panic!("expected budget exhaustion"),
            Err(err) => err,
        };
        assert_eq!(err.to_string(), EXHAUSTED);

        // Credential probe exhausts budget and conservatively treats the field as matching.
        assert!(matches(&plan, code, &scope, |s| s == "current-password"));
        // Constant probe exhausts budget and answers None (not constant), keeping any guarded arm.
        assert!(constant(&plan, code, &scope).is_none());
    }
}
