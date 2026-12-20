//! Refusal effects of the runner's standard calls, over admitted arguments
//! and linked capabilities. The plan roster supplies the exhaustive domain.

use exact_core_eval::{Scope, Step, Trap};
use exact_plan::bytecode::{stdlib_checks_string_extent, stdlib_list_stepped};
use exact_plan::{SlotsId, Stdlib, Value};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CallCheck {
    Total,
    Refuses,
    ListWork,
    StringExtent,
}

pub(crate) const fn check(function: Stdlib) -> CallCheck {
    use CallCheck::*;
    use Stdlib::*;
    if stdlib_checks_string_extent(function) {
        return StringExtent;
    }
    if stdlib_list_stepped(function) {
        return match function {
            Slice | Includes | IndexOf => ListWork,
            _ => Refuses,
        };
    }
    match function {
        SortBy | ToFixed | FormatNumber | FormatDecimal | Map | Filter | Frame | RangeFrame
        | Measure | ElementFromPoint | ElementsFromPoint | QuerySelectorAll => Refuses,
        // Route verbs return the previous value and report a declined move
        // through the router, separately from the expression evaluator.
        Open | Push | Replace | Back | Select | Go | Reset | SharedFiles | PerformanceNow
        | FormatTime | Length | IsEmpty | ToString | Floor | Max | Min | Stack | Top | Depth
        | Params | SearchParam | Trim | First | At | FormatDate | StartsWith | EndsWith
        | ParseNumber | Ceil | Round | CalendarDiff | FormatDay | Sin | Cos | Fragment => Total,
        // Handled by `stdlib_checks_string_extent` / `stdlib_list_stepped` above.
        Join | Concat | Flat | Sum | Split | Range | Slice | Includes | IndexOf
        | EncodeRouteSegment | EncodeURIComponent | ReplaceAll | EscapeHtml | ToLowerCase
        | ToUpperCase | T => {
            unreachable!()
        }
    }
}

pub(crate) fn can_refuse(function: Stdlib) -> bool {
    check(function) != CallCheck::Total
}

pub(super) struct CallScope<'a> {
    pub(super) params: &'a [Value],
}
impl Scope for CallScope<'_> {
    fn slot(&mut self, _: SlotsId, pc: usize) -> Result<Value, Trap> {
        Err(Trap::Malformed { pc })
    }
    fn executable(&self, _: u32) -> Option<std::rc::Rc<[Step]>> {
        None
    }
    fn cut(&self, _: Option<u32>) -> Option<u16> {
        Some(0)
    }
    fn param(&self, index: u16, pc: usize) -> Result<Value, Trap> {
        self.params
            .get(index as usize)
            .cloned()
            .ok_or(Trap::BadParam { pc, index })
    }
}

#[cfg(test)]
#[test]
fn runner_refusals_are_ordered_standard_calls() {
    use exact_core_eval::{lower, run};
    use exact_plan::{asm::Asm, builder::PlanBuilder};

    let mut builder = PlanBuilder::new(exact_kernel_style::SCHEMA_DIGEST, 1);
    let programs = Stdlib::ALL.map(|function| {
        let mut code = Asm::new();
        for i in 0..function.arity() {
            code.load_param(i as u16);
        }
        code.call(function);
        (function, builder.code(code))
    });
    let plan = builder.finish().unwrap();
    const MAX_LIST_STEPS: usize = 65_536;
    let large = MAX_LIST_STEPS + 1;
    let number = Value::Number(1.);
    let numbers = Value::list(vec![number.clone(); large]);
    let words = Value::list(vec![Value::str("a"); large]);
    let nested = Value::list(vec![numbers.clone()]);
    let text = Value::str(&"a".repeat(large));
    let variants = [&numbers, &words, &nested];
    let mut refuses = Vec::new();
    for (function, code) in programs {
        let Ok(steps) = lower(plan.code(code)) else {
            continue;
        };
        for (variant, list) in variants.into_iter().enumerate() {
            let mut args = function
                .params()
                .iter()
                .enumerate()
                .map(|(i, ty)| match *ty {
                    "any" | "list<number>" if i == 0 => list.clone(),
                    "any" if variant == 0 => Value::list(Vec::new()),
                    "any" => Value::str("missing"),
                    "number" => Value::Number(if i == 1 { 0. } else { large as f64 }),
                    "string" if i == 0 && variant == 0 => Value::str(""),
                    "string" if i == 0 => text.clone(),
                    _ => Value::str(""),
                })
                .collect::<Vec<_>>();
            if function.localized() {
                args.push(Value::str(""));
            }
            let mut scope = CallScope { params: &args };
            if matches!(run(&steps, &plan, &mut scope), Err(error) if !matches!(error, Trap::TypeMismatch { .. } | Trap::MissingCapability { .. }))
            {
                refuses.push(function);
                break;
            }
        }
    }
    let unordered = |classified: fn(Stdlib) -> bool| {
        refuses
            .iter()
            .copied()
            .filter(|f| !classified(*f))
            .collect::<Vec<_>>()
    };
    println!(
        "{} standard calls, {} observed runner refusals: {refuses:?}",
        Stdlib::ALL.len(),
        refuses.len()
    );
    assert!(refuses.len() >= 8);
    assert_eq!(unordered(can_refuse), []);
    assert_eq!(
        unordered(|f| f != Stdlib::EncodeRouteSegment && can_refuse(f)),
        [Stdlib::EncodeRouteSegment],
    );
}

/// A compiled-once `fn` body (arithmetic on its arguments, as plan validation
/// checks) called with `args`: an arrow over its parameters, so an argument
/// is computed once however often the body reads it.
pub(crate) fn function(
    plan: &crate::plan::Plan,
    body: exact_plan::Code,
    args: &[String],
) -> Result<String, String> {
    use exact_plan::Opcode as O;
    let mut stack = Vec::new();
    for ins in exact_plan::bytecode::instructions(plan.code(body)) {
        let ins = ins.map_err(|e| format!("{e:?}"))?;
        let value = match ins.op {
            O::Number => crate::expr::literal(&Value::Number(ins.number)).ok_or("function body")?,
            O::LoadLocal => format!("p{}", ins.args[0]),
            O::Neg => format!("(-{})", stack.pop().ok_or("function body")?),
            O::Return => break,
            op => {
                let b = stack.pop().ok_or("function body")?;
                let a = stack.pop().ok_or("function body")?;
                let sign = match op {
                    O::Add => "+",
                    O::Sub => "-",
                    O::Mul => "*",
                    O::Div => "/",
                    O::Rem => "%",
                    _ => return Err(format!("function body {op:?}")),
                };
                format!("({a}{sign}{b})")
            }
        };
        stack.push(value);
    }
    let [value] = &stack[..] else {
        return Err("function body".into());
    };
    let params: Vec<String> = (0..args.len()).map(|n| format!("p{n}")).collect();
    Ok(format!(
        "(({})=>{value})({})",
        params.join(","),
        args.join(",")
    ))
}
