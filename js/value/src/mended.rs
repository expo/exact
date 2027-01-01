//! The second pass over an answer with a marked list (LLP 1016.005 D6).
use exact_plan::{FetchesRow, Plan, SourcesRow, TypesId};

/// What `pass` reads from the body. When it refuses the body and a marked list can leave out
/// the items at fault, it reads the rest.
#[inline(always)]
pub fn read<T, E>(
    plan: &Plan,
    row: &FetchesRow,
    ty: TypesId,
    body: &[u8],
    pass: impl Fn(&[u8]) -> Result<T, E>,
) -> Result<T, E> {
    let read = pass(body);
    #[cfg(exact_skipped_lists)]
    if read.is_err() && plan.has_skipped_lists() {
        if let Some(body) = without_misfits(plan, row, ty, body) {
            return pass(body.as_bytes());
        }
    }
    #[cfg(not(exact_skipped_lists))]
    let _ = (plan, row, ty);
    read
}

/// As [`read`], for the answer of a source that a host gives as JSON.
pub fn answer<T>(
    plan: &Plan,
    source: &SourcesRow,
    answer: &serde_json::Value,
    pass: impl Fn(&serde_json::Value) -> Result<T, String>,
) -> Result<T, String> {
    let read = pass(answer);
    #[cfg(exact_skipped_lists)]
    if read.is_err() && plan.has_skipped_lists() {
        let shape = crate::PlanShapes::answers(plan).answer(source)?;
        if let Some(text) = mend(&answer.to_string(), &[], &shape) {
            return pass(&serde_json::from_str(&text).map_err(|e| e.to_string())?);
        }
    }
    #[cfg(not(exact_skipped_lists))]
    let _ = (plan, source);
    read
}

#[cfg(exact_skipped_lists)]
#[cold]
fn without_misfits(plan: &Plan, row: &FetchesRow, ty: TypesId, body: &[u8]) -> Option<String> {
    use crate::{declared::pointer_token, PlanShapes};
    let source = plan.source(row.source);
    let mut shapes = PlanShapes::answers(plan);
    // A page of a list has a type of its own.
    let shape = match source.ty == ty {
        true => shapes.answer(source),
        false => shapes.shape(ty),
    }
    .ok()?;
    let pointer: Vec<_> = (plan.str(row.pointer).split('/').skip(1))
        .map(pointer_token)
        .collect();
    mend(std::str::from_utf8(body).ok()?, &pointer, &shape)
}

/// The body without its misfits, after a warning for each marked list. None if none left any out.
#[cfg(exact_skipped_lists)]
fn mend(body: &str, pointer: &[std::borrow::Cow<'_, str>], shape: &crate::Shape) -> Option<String> {
    let body = crate::skipped::mend(body, pointer, shape)?;
    let lines = shape.take_skipped();
    if lines.is_empty() {
        return None;
    }
    crate::skipped::write(lines);
    Some(body)
}
