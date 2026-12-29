//! Compiled-once Contract `fn` bodies: what a `CallFn` may run.
#[cfg(exact_functions)]
use crate::{bytecode, code_pool, Opcode, PlanError};
use crate::{Code, Plan};

impl Plan {
    /// True when `row.body` contains only pure numeric arithmetic over parameters and finite literals.
    #[cfg(exact_functions)]
    pub fn is_arithmetic_function(&self, row: &crate::FunctionsRow) -> bool {
        let body = self.code_at(row.body);
        let ok = bytecode::instructions(&body).all(|ins| {
            ins.is_ok_and(|op| {
                matches!(
                    op.op,
                    Opcode::Number
                        | Opcode::LoadLocal
                        | Opcode::Neg
                        | Opcode::Add
                        | Opcode::Sub
                        | Opcode::Mul
                        | Opcode::Div
                        | Opcode::Rem
                        | Opcode::Return
                )
            })
        });
        ok
    }

    /// Visit all code, including arithmetic interpreted directly by the call handler.
    #[inline]
    pub fn each_code(&self, f: &mut dyn FnMut(Code)) {
        self.each_step_body(f);
        #[cfg(exact_functions)]
        for row in &self.functions {
            f(row.body);
        }
    }

    /// A function body is arithmetic over its own arguments: numbers,
    /// argument loads and the number operators, ending in one `Return`. It
    /// makes no call, jump or callback, so a call costs what the expression
    /// it replaces costs, and no host needs more than the opcodes it lists.
    #[cfg(exact_functions)]
    pub(crate) fn validate_functions_in(
        &self,
        code: &mut code_pool::CodeReader<'_>,
    ) -> Result<(), PlanError> {
        for (i, row) in self.functions.iter().enumerate() {
            let bad = |field| PlanError::BadReference {
                table: "functions",
                row: i as u32,
                field,
            };
            if row.arity == 0 {
                return Err(bad("arity"));
            }
            let bytes = code.get(row.body).ok_or(bad("body"))?;
            let mut insns = alloc::vec::Vec::new();
            for op in bytecode::instructions(&bytes) {
                insns.push(op.map_err(|_| bad("body"))?);
            }
            let Some(last) = insns.last() else {
                return Err(bad("body"));
            };
            if last.op != Opcode::Return || insns.len() < 2 {
                return Err(bad("body"));
            }
            // Validate every opcode, finite numbers, pure stdlib, and linear stack/local bounds
            // when straight-line (and opcode/local/branch safety for branching bodies).
            let mut has_control = false;
            let mut max_locals = u64::from(row.arity);
            for (idx, op) in insns.iter().enumerate() {
                match op.op {
                    Opcode::Number if !op.number.is_finite() => return Err(bad("body")),
                    Opcode::BindLocal => max_locals = max_locals.saturating_add(1),
                    Opcode::DropLocal => {}
                    Opcode::Map | Opcode::Filter => {
                        has_control = true;
                        max_locals = max_locals.saturating_add(2);
                    }
                    Opcode::Jump | Opcode::JumpIfFalse | Opcode::JumpIfNone => {
                        has_control = true;
                    }
                    Opcode::LoadLocal if op.args[0] >= max_locals => return Err(bad("body")),
                    Opcode::Call => {
                        let ok_call = crate::Stdlib::from_wire(op.args[0] as u8).is_some_and(|f| {
                            !matches!(
                                f,
                                crate::Stdlib::Map
                                    | crate::Stdlib::Filter
                                    | crate::Stdlib::Frame
                                    | crate::Stdlib::Measure
                                    | crate::Stdlib::RangeFrame
                                    | crate::Stdlib::ScrollMetrics
                                    | crate::Stdlib::Stack
                                    | crate::Stdlib::Top
                                    | crate::Stdlib::UtcOffsetAt
                                    | crate::Stdlib::TimestampAt
                            )
                        });
                        if !ok_call {
                            return Err(bad("body"));
                        }
                    }
                    Opcode::Return => {
                        if idx + 1 != insns.len() {
                            return Err(bad("body"));
                        }
                    }
                    Opcode::Number
                    | Opcode::Bool
                    | Opcode::Str
                    | Opcode::None
                    | Opcode::Unit
                    | Opcode::Some
                    | Opcode::LoadLocal
                    | Opcode::Pop
                    | Opcode::Field
                    | Opcode::Record
                    | Opcode::List
                    | Opcode::Add
                    | Opcode::Sub
                    | Opcode::Mul
                    | Opcode::Div
                    | Opcode::Rem
                    | Opcode::Neg
                    | Opcode::Eq
                    | Opcode::Ne
                    | Opcode::Lt
                    | Opcode::Le
                    | Opcode::Gt
                    | Opcode::Ge
                    | Opcode::Not
                    | Opcode::Concat
                    | Opcode::Unwrap
                    | Opcode::CountScalars => {}
                    _ => return Err(bad("body")),
                }
            }
            if !has_control {
                let mut depth = 0usize;
                let mut locals = u64::from(row.arity);
                for op in &insns {
                    let (pops, pushes) = match op.op {
                        Opcode::Number | Opcode::Bool | Opcode::Str | Opcode::None | Opcode::Unit => (0, 1),
                        Opcode::LoadLocal if op.args[0] < locals => (0, 1),
                        Opcode::BindLocal => { locals += 1; (1, 0) }
                        Opcode::DropLocal if locals > u64::from(row.arity) => { locals -= 1; (0, 0) }
                        Opcode::Pop => (1, 0),
                        Opcode::Some | Opcode::Neg | Opcode::Not | Opcode::Field | Opcode::Unwrap | Opcode::CountScalars => (1, 1),
                        Opcode::Add | Opcode::Sub | Opcode::Mul | Opcode::Div | Opcode::Rem | Opcode::Eq | Opcode::Ne | Opcode::Lt | Opcode::Le | Opcode::Gt | Opcode::Ge | Opcode::Concat => (2, 1),
                        Opcode::List => (op.args[0] as usize, 1),
                        Opcode::Record => (self.types.get(op.args[0] as usize).ok_or(bad("body"))?.fields.len as usize, 1),
                        Opcode::Call => (crate::Stdlib::from_wire(op.args[0] as u8).ok_or(bad("body"))?.arity(), 1),
                        Opcode::Return if depth == 1 => (1, 0),
                        _ => return Err(bad("body")),
                    };
                    depth = depth.checked_sub(pops).ok_or(bad("body"))? + pushes;
                }
            }
        }
        Ok(())
    }
}
