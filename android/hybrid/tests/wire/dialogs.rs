//! Reader for the dialog table delivered to the Android host.
use super::DIALOG_TAIL_MAGIC;
use exact_android::dialogs::{DialogTail, DialogTailAction, DialogTailRow};

/// Decode a framed `EXDG` dialog tail from the start of `slice`, returning the parsed tail and
/// the exact byte count consumed so callers can parse trailing blocks after `EXDG`.
pub fn decode_dialog_tail_prefix(slice: &[u8]) -> Option<(DialogTail, usize)> {
    let mut off = 0usize;
    let take_u8 = |off: &mut usize| -> Option<u8> {
        let v = *slice.get(*off)?;
        *off += 1;
        Some(v)
    };
    let take_u32 = |off: &mut usize| -> Option<u32> {
        let end = off.checked_add(4)?;
        let v = u32::from_le_bytes(slice.get(*off..end)?.try_into().ok()?);
        *off = end;
        Some(v)
    };
    let take_str = |off: &mut usize| -> Option<String> {
        let len = take_u32(off)? as usize;
        let end = off.checked_add(len)?;
        let s = std::str::from_utf8(slice.get(*off..end)?).ok()?.to_owned();
        *off = end;
        Some(s)
    };
    if take_u32(&mut off)? != DIALOG_TAIL_MAGIC {
        return None;
    }
    let count = take_u32(&mut off)? as usize;
    if count > slice.len().saturating_sub(off) / 13 {
        return None;
    }
    let mut dialogs = Vec::with_capacity(count.min(256));
    for _ in 0..count {
        let node = take_u32(&mut off)?;
        let generation = take_u32(&mut off)?;
        let kind = take_u8(&mut off)?;
        let commanded = take_u8(&mut off)? != 0;
        let closedby = take_u8(&mut off)?;
        let open = take_u8(&mut off)? != 0;
        let grabber = take_u8(&mut off).filter(|&value| value <= 2)?;
        let title = take_str(&mut off)?;
        let detents = take_str(&mut off)?;
        let message = take_str(&mut off)?;
        let act_count = take_u32(&mut off)? as usize;
        if act_count > slice.len().saturating_sub(off) / 10 {
            return None;
        }
        let mut actions = Vec::with_capacity(act_count.min(64));
        for _ in 0..act_count {
            let act_node = take_u32(&mut off)?;
            let act_gen = take_u32(&mut off)?;
            let style = take_u8(&mut off)?;
            let enabled = take_u8(&mut off)? != 0;
            let act_title = take_str(&mut off)?;
            let act_test_id = take_str(&mut off)?;
            actions.push(DialogTailAction {
                node: act_node,
                generation: act_gen,
                style,
                enabled,
                title: act_title,
                test_id: act_test_id,
            });
        }
        dialogs.push(DialogTailRow {
            node,
            generation,
            kind,
            commanded,
            closedby,
            open,
            grabber,
            title,
            detents,
            message,
            actions,
        });
    }
    let open_count = take_u32(&mut off)? as usize;
    if open_count > slice.len().saturating_sub(off) / 4 {
        return None;
    }
    let mut open_stack = Vec::with_capacity(open_count.min(64));
    for _ in 0..open_count {
        open_stack.push(take_u32(&mut off)?);
    }
    Some((
        DialogTail {
            dialogs,
            open_stack,
        },
        off,
    ))
}
