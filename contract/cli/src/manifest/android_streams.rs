//! Declared streams beside a sign-in on Android (LLP 1016.000 D12).
use super::Manifest;
use exact_plan::{bytecode, bytecode::Instruction, Code, Opcode, Plan, StrId};

impl Manifest {
    /// [`Self::native_streams`] for an Android app, which can also have a sign-in. Its host keeps
    /// only the subject of the account, so each stream names the subject in its request and
    /// waits for a sign-in. A new account then replaces the connection (D7).
    pub fn android_streams(&self, plan: &Plan, standalone: bool) -> Result<String, String> {
        let streams = self.json["event_streams"].is_object();
        if streams && (!standalone || self.draws_in_rust()) {
            return Err(super::NO_STREAMS.into());
        }
        let rows = self.stream_rows(plan, false)?;
        if self.json.get("auth").is_none() {
            return Ok(rows);
        }
        for name in rows.lines().filter_map(|row| row.split(' ').next()) {
            let named = |row: &&exact_plan::ResourcesRow| plan.str(row.name) == name;
            let row = (plan.resources.iter().find(named)).ok_or("A stream has no resource")?;
            // A new `with` value keeps the last event, so it cannot tell accounts apart.
            let request = row.args.len as usize - row.context as usize;
            let subject = (row.args.iter().take(request)).any(|arg| {
                let ops = ops(plan, plan.arg(arg).expr);
                reads(plan, &ops, "subject") && ends(&ops[2..])
            });
            let gated = row
                .gate
                .iter()
                .any(|gate| signed_in(plan, plan.arg(gate).expr));
            if !subject || !gated {
                return Err(format!("With `auth`, bind the stream `{name}` to the signed-in account on Android. Read `resource account = exactAccount()`, pass `account.subject` to the source of `{name}` and start its gate with `when account.state == \"signed-in\"`."));
            }
        }
        Ok(rows)
    }
}

fn ops(plan: &Plan, code: Code) -> Vec<Instruction> {
    bytecode::instructions(&plan.code_at(code))
        .map_while(Result::ok)
        .collect()
}

fn ends(ops: &[Instruction]) -> bool {
    matches!(ops, [end] if end.op == Opcode::Return)
}

/// Whether `ops` starts by reading `field` of `exactAccount()`.
fn reads(plan: &Plan, ops: &[Instruction], field: &str) -> bool {
    let [account, read, ..] = ops else {
        return false;
    };
    if account.op != Opcode::LoadResource || read.op != Opcode::Field {
        return false;
    }
    let row = &plan.resources[account.args[0] as usize];
    let fields = plan.type_(row.ty).fields;
    let name = fields.iter().nth(read.args[0] as usize);
    plan.str(row.source) == "exactAccount"
        && name.is_some_and(|id| plan.str(plan.field(id).name) == field)
}

/// Whether `code` is false unless the account is signed in: it starts with that comparison, or with
/// a derive of it, and only `&&` follows.
fn signed_in(plan: &Plan, code: Code) -> bool {
    let ops = ops(plan, code);
    let mut rest = match &ops[..] {
        [_, _, state, same, rest @ ..]
            if reads(plan, &ops, "state")
                && state.op == Opcode::Str
                && plan.str(StrId(state.args[0] as u32)) == "signed-in"
                && same.op == Opcode::Eq =>
        {
            rest
        }
        // A derive reads only what is above it, so this ends.
        [derive, rest @ ..]
            if derive.op == Opcode::LoadDerive
                && signed_in(plan, plan.derives[derive.args[0] as usize].body) =>
        {
            rest
        }
        _ => return false,
    };
    // Follow what a false comparison does. A false side of `&&` jumps to where it is loaded again.
    while let [bind, load, jump, after @ ..] = rest {
        if [bind.op, load.op, jump.op]
            != [Opcode::BindLocal, Opcode::LoadLocal, Opcode::JumpIfFalse]
        {
            return false;
        }
        let target = after.iter().position(|op| op.pc as u64 == jump.args[0]);
        rest = match target.map(|at| &after[at..]) {
            Some([load, drop, end @ ..])
                if [load.op, drop.op] == [Opcode::LoadLocal, Opcode::DropLocal] =>
            {
                end
            }
            _ => return false,
        };
    }
    ends(rest)
}
