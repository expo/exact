//! Compiled-once Contract `fn` bodies: what a `CallFn` may run.
use crate::{bytecode, code_pool, Opcode, Plan, PlanError};

impl Plan {
    /// How many values `CallFn` of `functions[id]` takes from the stack; 0 for an
    /// index the plan does not hold, which validation refuses.
    pub fn call_arity(&self, id: u64) -> usize {
        (self.functions.get(id as usize)).map_or(0, |f| usize::from(f.arity))
    }

    /// A function body is arithmetic over its own arguments: numbers,
    /// argument loads and the number operators, ending in one `Return`. It
    /// makes no call, jump or callback, so a call costs what the expression
    /// it replaces costs, and no host needs more than the opcodes it lists.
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
            let bytes = code.get(row.body).ok_or(bad("body"))?;
            let (mut depth, mut returned) = (0usize, false);
            let mut ops = bytecode::instructions(&bytes).peekable();
            while let Some(op) = ops.next() {
                let op = op.map_err(|_| bad("body"))?;
                let (pops, pushes) = match op.op {
                    Opcode::Number => (0, 1),
                    Opcode::LoadLocal if op.args[0] < u64::from(row.arity) => (0, 1),
                    Opcode::Neg => (1, 1),
                    Opcode::Add | Opcode::Sub | Opcode::Mul | Opcode::Div | Opcode::Rem => (2, 1),
                    Opcode::Return if ops.peek().is_none() && depth == 1 => (1, 0),
                    _ => return Err(bad("body")),
                };
                returned = op.op == Opcode::Return;
                depth = depth.checked_sub(pops).ok_or(bad("body"))? + pushes;
            }
            if !returned {
                return Err(bad("body"));
            }
        }
        Ok(())
    }
}
