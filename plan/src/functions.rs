//! Compiled-once Contract `fn` bodies: what a `CallFn` may run.
#[cfg(exact_functions)]
use crate::{bytecode, code_pool, FunctionsRow, Opcode, PlanError, TypeKind};
use crate::{Code, Plan};

/// How a call runs a function's body, and what it leaves.
#[cfg(exact_functions)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FunctionForm {
    /// Number operators on number parameters, which the call runs itself.
    Arithmetic,
    /// Evaluator steps that leave a number.
    Number,
    /// Evaluator steps that leave a bool.
    Bool,
}

#[cfg(exact_functions)]
impl FunctionsRow {
    /// The row's form. A decoded plan holds no other value.
    pub fn form(&self) -> FunctionForm {
        match self.form {
            0 => FunctionForm::Arithmetic,
            1 => FunctionForm::Number,
            _ => FunctionForm::Bool,
        }
    }
}

#[cfg(exact_functions)]
impl FunctionForm {
    /// The kind of the value that a call leaves.
    pub fn result(self) -> TypeKind {
        match self {
            Self::Arithmetic | Self::Number => TypeKind::Number,
            Self::Bool => TypeKind::Bool,
        }
    }
}

impl Plan {
    /// Visit all code, including arithmetic interpreted directly by the call handler.
    #[inline]
    pub fn each_code(&self, f: &mut dyn FnMut(Code)) {
        self.each_step_body(f);
        #[cfg(exact_functions)]
        for row in &self.functions {
            if row.form() == FunctionForm::Arithmetic {
                f(row.body);
            }
        }
    }

    /// The function bodies that run on evaluator steps.
    #[inline]
    pub(crate) fn each_general_function(&self, _f: &mut dyn FnMut(Code)) {
        #[cfg(exact_functions)]
        for row in &self.functions {
            if row.form() != FunctionForm::Arithmetic {
                _f(row.body);
            }
        }
    }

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
            if row.form > FunctionForm::Bool as u8 {
                return Err(bad("form"));
            }
            if row.arity == 0 {
                return Err(bad("arity"));
            }
            let bytes = code.get(row.body).ok_or(bad("body"))?;
            let valid = if row.form() == FunctionForm::Arithmetic {
                arithmetic(row, &bytes)
            } else {
                closed(i, &bytes)
            };
            valid.ok_or(bad("body"))?;
        }
        Ok(())
    }
}

/// Numbers, argument loads and the number operators, ending in one `Return`. The body
/// makes no call, jump or callback, so a call costs what the expression it replaces
/// costs, and no host needs more than the opcodes it lists.
#[cfg(exact_functions)]
fn arithmetic(row: &FunctionsRow, bytes: &[u8]) -> Option<()> {
    let (mut depth, mut returned) = (0usize, false);
    let mut ops = bytecode::instructions(bytes).peekable();
    while let Some(op) = ops.next() {
        let op = op.ok()?;
        let (pops, pushes) = match op.op {
            Opcode::Number if op.number.is_finite() => (0, 1),
            Opcode::LoadLocal if op.args[0] < u64::from(row.arity) => (0, 1),
            Opcode::Neg => (1, 1),
            Opcode::Add | Opcode::Sub | Opcode::Mul | Opcode::Div | Opcode::Rem => (2, 1),
            Opcode::Return if ops.peek().is_none() && depth == 1 => (1, 0),
            _ => return None,
        };
        returned = op.op == Opcode::Return;
        depth = depth.checked_sub(pops)? + pushes;
    }
    returned.then_some(())
}

/// Whether a body reads nothing beside its locals. It calls only earlier rows, so no
/// chain of calls comes back to it.
#[cfg(exact_functions)]
fn closed(index: usize, bytes: &[u8]) -> Option<()> {
    use Opcode::*;
    bytecode::instructions(bytes)
        .all(|op| {
            op.is_ok_and(|op| match op.op {
                CallFn => op.args[0] < index as u64,
                Number | Bool | Str | None | Some | Unit | Field | Record | List | Add | Concat
                | Sub | Mul | Div | Rem | Neg | Eq | Ne | Lt | Le | Gt | Ge | Not | Jump
                | JumpIfFalse | JumpIfNone | Unwrap | Pop | BindLocal | DropLocal | LoadLocal
                | Call | Return => true,
                _ => false,
            })
        })
        .then_some(())
}
