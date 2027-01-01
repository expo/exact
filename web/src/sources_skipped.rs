//! Lists that leave out the items that do not match (LLP 1016.005).
use crate::events::Template;
use crate::plan::Plan;
use crate::resource::Checked;
use exact_plan::{TypeKind, TypesId};

/// Whether a reply leaves out what does not match its marked lists (LLP 1016.005 D4).
#[derive(Clone, Copy)]
pub(crate) enum Marks<'a> {
    Strict,
    /// The answer of this source.
    Of(&'a str),
}

impl<'a> Marks<'a> {
    /// The answers of a package's operation are strict.
    pub(crate) fn of(plan: &Plan, source: &'a str) -> Self {
        match plan.has_skipped_lists() && plan.module_named(source).is_none() {
            true => Self::Of(source),
            false => Self::Strict,
        }
    }

    /// The replies to the sends of a mutation. One decoder reads them all, so their sources must
    /// be marked alike.
    pub(crate) fn sent(plan: &'a Plan, mutation: usize) -> Checked<Self> {
        if !plan.has_skipped_lists() {
            return Ok(Self::Strict);
        }
        let code = plan.code_bytes();
        let mut names = exact_plan::bytecode::instructions(&code)
            .flatten()
            .filter(|op| op.op == exact_plan::Opcode::Send && op.args[0] as usize == mutation)
            .map(|op| plan.str(exact_plan::StrId(op.args[1] as u32)));
        let Some(first) = names.next() else {
            return Ok(Self::Strict);
        };
        let marks = Self::of(plan, first);
        let inside = holds_mark(plan, plan.mutations[mutation].ty);
        let same = |name| {
            let other = Self::of(plan, name);
            marks.answer(plan).is_some() == other.answer(plan).is_some()
                && (matches!(marks, Self::Strict) == matches!(other, Self::Strict) || !inside)
        };
        match names.find(|name| !same(name)) {
            None => Ok(marks),
            Some(other) => Err(format!(
                "mutation `{}` sends to `{first}` and `{other}`, and `skip invalid` applies to only one of their answers. Declare a mutation for each.",
                plan.str(plan.mutations[mutation].name)
            )),
        }
    }

    /// The name that a warning gives the answer, when it is a marked list itself.
    pub(super) fn answer(self, plan: &Plan) -> Option<String> {
        let Self::Of(name) = self else { return None };
        let source = plan.sources.iter().find(|row| plan.str(row.name) == name)?;
        plan.skips_answer(source).then(|| name.to_owned())
    }
}

/// Whether a field inside this type is a marked list.
pub(super) fn holds_mark(plan: &Plan, ty: TypesId) -> bool {
    let row = plan.type_(ty);
    row.elem.is_some_and(|elem| holds_mark(plan, elem))
        || row.kind == TypeKind::Record
            && (row.fields.iter())
                .any(|id| plan.skips_field(id) || holds_mark(plan, plan.field(id).ty))
}

/// `$told` reads one answer and then warns, because an answer can hold a list many times. `$skip`
/// leaves out the items that do not match, unless they passed a limit or the app threw. `$own`
/// notes what the app throws, and `$items` reads an unmarked list with it.
pub(super) const HELPER: &str = "let $threw;const $left=new Map();function $own(v,n){try{return v[n]}catch(e){$threw=true;throw e}}function $items(list,decode){const kept=[],n=$own(list,'length');for(let i=0;i<n;i++)kept.push(decode($own(list,i)));return kept}function $skip(list,decode,name){const kept=[],n=$own(list,'length'),seen=$left.get(name)||[0,0,''];$left.set(name,seen);seen[0]+=n;for(let i=0;i<n;i++){const v=$own(list,i);try{kept.push(decode(v))}catch(e){if($threw||/ValueTooLarge$|exceeds the declared maximum \\d+$/.test(e.message))throw e;if(!seen[1]++)seen[2]='item '+i+': '+e.message}}return kept}function $told(read){$threw=false;$left.clear();const answer=read();for(const[name,[n,out,first]]of $left)if(out)console.warn(name+' left out '+out+' of '+n+' items. The first was '+first+'.'+(out===n?' The declared type is probably wrong.':''));return answer}";

/// The page reader of app.ts's answers notes what the app throws as `$items` does.
pub(super) fn page_lists(plan: &Plan, script: &mut String) -> Checked<()> {
    if plan.has_skipped_lists() {
        script.patch("length=input.length;", "length=$own(input,'length');")?;
        script.patch("=decode(input[i]);", "=decode($own(input,i));")?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "sources_skipped_tests.rs"]
mod tests;
