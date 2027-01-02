use std::{ffi::c_void, ptr};

/// Literal names on fixed mounts keep both their slot and their host number.
/// A region can replace a named row even when its name is a literal.
pub fn fixed(p: &exact_plan::Plan) -> bool {
    p.bindings.iter().all(|b| {
        b.kind != exact_plan::BindingKind::Prop
            || b.id != exact_schema::PropId::TestId as u16
            || (p.regions.is_empty()
                && exact_core_plan::direct(&p.code_at(b.expr), exact_plan::Opcode::Str).is_some())
    })
}

#[derive(Default)]
pub struct Cursor {
    since: Option<(u64, u64)>,
    /// In the order of the slots, as the engine gives them.
    names: Vec<(u32, u32, Box<str>)>,
}

impl Cursor {
    #[inline]
    pub fn matches_stamp(&self, stamp: Option<(u64, u64)>) -> bool {
        self.since == stamp
    }
}

pub type Receive = extern "C" fn(*mut c_void, u32, u32, *const u8, usize);

/// `query` visits the nodes from the slot `from` on. Those before it have the names that the cursor has.
///
/// # Safety
/// The cursor is null or belongs to this exclusive UIKit session turn.
#[inline]
pub unsafe fn read_test_identifiers(
    from: u32,
    query: impl FnMut(Option<(u64, u64)>, &mut dyn FnMut(u32, u32, &str)) -> Option<(u64, u64)>,
    mut cursor: *mut Cursor,
    context: *mut c_void,
    receive: Receive,
) -> *mut Cursor {
    if cursor.is_null() {
        cursor = Box::into_raw(Box::default());
    }
    publish::<false>(&mut *cursor, from, query, |slot, id, value| {
        let (bytes, count) = value.map_or((ptr::null(), 0), |s| (s.as_ptr(), s.len()));
        receive(context, slot, id, bytes, count);
    });
    cursor
}

fn publish<const EXCESS: bool>(
    state: &mut Cursor,
    from: u32,
    mut query: impl FnMut(Option<(u64, u64)>, &mut dyn FnMut(u32, u32, &str)) -> Option<(u64, u64)>,
    mut emit: impl FnMut(u32, u32, Option<&str>),
) {
    let mut names = std::mem::take(&mut state.names);
    let kept = names.partition_point(|(slot, ..)| *slot < from);
    let mut old = names.split_off(kept).into_iter().peekable();
    let mut changed = Vec::new();
    let stamp = query(state.since, &mut |slot, id, name| {
        while let Some((gone, ..)) = old.next_if(|(last, ..)| *last < slot) {
            emit(gone, 0, None);
        }
        let last = old.next_if(|(last, ..)| *last == slot);
        if name.is_empty() {
            if last.is_some() {
                emit(slot, id, None);
            }
            return;
        }
        let same = last.filter(|(_, last, text)| !EXCESS && *last == id && **text == *name);
        if same.is_none() {
            changed.push(names.len());
        }
        names.push(same.unwrap_or_else(|| (slot, id, name.into())));
    });
    // Without a new stamp nothing was visited.
    let Some((incarnation, epoch)) = stamp else {
        names.extend(old);
        state.names = names;
        return;
    };
    for (gone, ..) in old {
        emit(gone, 0, None);
    }
    for (slot, id, name) in changed.into_iter().map(|at| &names[at]) {
        emit(*slot, *id, Some(name));
    }
    state.names = names;
    state.since = (incarnation != 0).then_some((incarnation, epoch));
}

/// # Safety
/// The cursor is null or belongs to this exclusive UIKit session turn.
pub unsafe fn read(
    engine: &crate::CoreEngine,
    cursor: *mut Cursor,
    context: *mut c_void,
    receive: Receive,
) -> *mut Cursor {
    read_test_identifiers(
        0,
        |since, f| engine.test_identifiers(since, |slot, id, name| f(slot, id, name)),
        cursor,
        context,
        receive,
    )
}

/// # Safety
/// The cursor is null or was returned by the identifier reader and has not been freed.
#[no_mangle]
pub unsafe extern "C" fn exact_identifier_cursor_free(cursor: *mut Cursor) {
    if !cursor.is_null() {
        drop(Box::from_raw(cursor));
    }
}

crate::core_entries!(@identifiers super::Session,
    cfg_attr(any(not(feature = "captured-archive"), exact_apple_canvas), no_mangle)
);

#[cfg(all(test, not(any(exact_apple_canvas, exact_core_product))))]
mod tests {
    use super::*;

    #[test]
    fn publish_emits_only_changed_identifiers_unless_seeded() {
        let mut state = Cursor::default();
        assert!(state.matches_stamp(None));
        assert!(!state.matches_stamp(Some((1, 1))));
        let mut run = |id, name: Option<&str>, excess| {
            let mut updates = Vec::new();
            let query = |_, f: &mut dyn FnMut(u32, u32, &str)| {
                if let Some(name) = name {
                    f(2, id, name);
                }
                Some((1, 1))
            };
            let emit =
                |slot, id, value: Option<&str>| updates.push((slot, id, value.map(str::to_owned)));
            if excess {
                publish::<true>(&mut state, 0, query, emit);
            } else {
                publish::<false>(&mut state, 0, query, emit);
            }
            updates
        };
        let same = Some("same");
        let initial = [(2, 2, Some("same".into()))];
        assert_eq!(run(2, same, false), initial);
        assert!(run(2, same, false).is_empty());
        assert_eq!(run(2, same, true), initial);
        assert_eq!(run(2, Some(""), false), [(2, 2, None)]);
        assert_eq!(run(2, same, false), initial);
        assert!(run(2, same, false).is_empty());
        assert_eq!(run(2, None, false), [(2, 0, None)]);
        assert!(state.names.is_empty());
        assert!(state.matches_stamp(Some((1, 1))));
        assert!(!state.matches_stamp(Some((1, 2))));
    }

    #[test]
    fn publish_keeps_the_names_before_a_slot() {
        let mut state = Cursor::default();
        let mut run = |from, names: &[(u32, u32, &str)]| {
            let mut updates = Vec::new();
            let query = |_, f: &mut dyn FnMut(u32, u32, &str)| {
                names
                    .iter()
                    .for_each(|(slot, id, name)| f(*slot, *id, name));
                Some((1, 1))
            };
            publish::<false>(&mut state, from, query, |slot, _, value| {
                updates.push((slot, value.map(str::to_owned)));
            });
            let held = state
                .names
                .iter()
                .map(|(slot, ..)| *slot)
                .collect::<Vec<_>>();
            (updates, held)
        };
        run(0, &[(1, 1, "a"), (3, 3, "c"), (5, 5, "e")]);
        let (updates, held) = run(3, &[(3, 3, "c"), (4, 4, "d")]);
        assert_eq!(updates, [(5, None), (4, Some("d".into()))]);
        assert_eq!(held, [1, 3, 4]);
        let (updates, held) = run(4, &[]);
        assert_eq!((updates, held), (vec![(4, None)], vec![1, 3]));
    }
}
