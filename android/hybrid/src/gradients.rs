//! P9 opt-in `EXGR` (`Table::LinearGradient`) delta wire tail (`--cfg exact_gradients`) for
//! `android/hybrid`.
//!
//! Emits 0 bytes when no linear-gradient rows exist or changed (`P9`). Light/dark stops are
//! resolved on the owner thread against each node's effective `Table::ColourScope` and host
//! appearance (`P12`), matching `Paint` and `EXVC`.

use crate::delta::rgba_to_argb;
use exact_scene::{LinearGradient, Revision, Snapshot, Table};
use std::collections::{BTreeMap, BTreeSet};

/// 4-byte magic (`"EXGR"`) identifying the trailing `Table::LinearGradient` table in a delta frame.
pub const GRADIENT_TAIL_MAGIC: u32 = 0x4558_4752;

/// Maximum stops carried by one `EXGR` linear gradient (matching `exact_scene::GradientRamp`).
pub const MAX_GRADIENT_STOPS: usize = 16;

const MIN_UPSERT_BYTES: usize = 4 + 16 + 1 + 2 * 8;

/// One resolved linear gradient row encoded in an `EXGR` delta tail.
#[derive(Clone, Debug, PartialEq)]
pub struct GradientTailRow {
    pub node: u32,
    pub start_x: f32,
    pub start_y: f32,
    pub end_x: f32,
    pub end_y: f32,
    /// Ordered `(position, argb)` stops with `position` in `0.0..=1.0`.
    pub stops: Vec<(f32, u32)>,
}

/// Decoded `EXGR` gradient delta wire tail.
#[derive(Clone, Debug, PartialEq)]
pub struct GradientTail {
    pub whole: bool,
    pub removals: Vec<u32>,
    pub upserts: Vec<GradientTailRow>,
}

fn build_gradient_row(snapshot: &Snapshot, id: u32, dark: bool) -> Option<GradientTailRow> {
    let (row, _) = snapshot.row::<LinearGradient>(id)?;
    if ![row.start_x, row.start_y, row.end_x, row.end_y]
        .iter()
        .all(|v| v.is_finite())
    {
        return None;
    }
    let ramp = if dark { &row.dark } else { &row.light };
    let count = ramp.count as usize;
    let limit = ramp.stops.len().min(MAX_GRADIENT_STOPS);
    if !(2..=limit).contains(&count) {
        return None;
    }
    let mut stops = Vec::with_capacity(count);
    let mut prev = 0.0f32;
    for stop in &ramp.stops[..count] {
        if !stop.at.is_finite() || !(0.0..=1.0).contains(&stop.at) || stop.at < prev {
            return None;
        }
        prev = stop.at;
        stops.push((stop.at, rgba_to_argb(stop.rgba)));
    }
    Some(GradientTailRow {
        node: id,
        start_x: row.start_x,
        start_y: row.start_y,
        end_x: row.end_x,
        end_y: row.end_y,
        stops,
    })
}

/// Encode incremental or whole `Table::LinearGradient` rows into `buf` as an `EXGR` tail block.
/// Writes 0 bytes when no gradient nodes exist or changed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn encode_gradient_tail(
    buf: &mut Vec<u8>,
    whole: bool,
    rev: Option<&Revision>,
    snapshot: &Snapshot,
    node_entries: &[(u32, u8)],
    host_dark: bool,
    ignore_colour_scope: bool,
    live_gradients: &mut BTreeSet<u32>,
) {
    let mut upserts: BTreeMap<u32, GradientTailRow> = BTreeMap::new();
    let mut removals: BTreeSet<u32> = BTreeSet::new();

    if whole {
        live_gradients.clear();
        for &(id, _) in node_entries {
            if snapshot.row::<LinearGradient>(id).is_some() {
                let dark =
                    crate::material::effective_dark(snapshot, id, host_dark, ignore_colour_scope);
                if let Some(row) = build_gradient_row(snapshot, id, dark) {
                    live_gradients.insert(id);
                    upserts.insert(id, row);
                }
            }
        }
        if upserts.is_empty() {
            return;
        }
    } else {
        let mut dirty: BTreeSet<u32> = BTreeSet::new();
        if let Some(rev) = rev {
            for row in &rev.gradients {
                dirty.insert(row.node);
            }
            for r in &rev.removals {
                if r.table == Table::LinearGradient as u32 || r.table == Table::Node as u32 {
                    let id = r.key as u32;
                    if live_gradients.contains(&id) && snapshot.row::<LinearGradient>(id).is_none()
                    {
                        live_gradients.remove(&id);
                        removals.insert(id);
                    }
                }
            }
        }
        // Scheme-scope updates and newly mounted nodes arrive with `MASK_PAINT` in `node_entries`.
        for &(id, mask) in node_entries {
            if (mask & crate::delta::MASK_PAINT != 0 || !live_gradients.contains(&id))
                && snapshot.row::<LinearGradient>(id).is_some()
            {
                dirty.insert(id);
            }
        }
        for id in dirty {
            if snapshot.item(id).is_some() {
                let dark =
                    crate::material::effective_dark(snapshot, id, host_dark, ignore_colour_scope);
                if let Some(row) = build_gradient_row(snapshot, id, dark) {
                    live_gradients.insert(id);
                    removals.remove(&id);
                    upserts.insert(id, row);
                    continue;
                }
            }
            if live_gradients.remove(&id) {
                removals.insert(id);
            }
        }
        if upserts.is_empty() && removals.is_empty() {
            return;
        }
    }

    buf.extend_from_slice(&GRADIENT_TAIL_MAGIC.to_le_bytes());
    buf.push(u8::from(whole));
    buf.extend_from_slice(&(removals.len() as u32).to_le_bytes());
    for id in removals {
        buf.extend_from_slice(&id.to_le_bytes());
    }
    buf.extend_from_slice(&(upserts.len() as u32).to_le_bytes());
    for row in upserts.into_values() {
        buf.extend_from_slice(&row.node.to_le_bytes());
        buf.extend_from_slice(&row.start_x.to_le_bytes());
        buf.extend_from_slice(&row.start_y.to_le_bytes());
        buf.extend_from_slice(&row.end_x.to_le_bytes());
        buf.extend_from_slice(&row.end_y.to_le_bytes());
        buf.push(row.stops.len() as u8);
        for (at, argb) in row.stops {
            buf.extend_from_slice(&at.to_le_bytes());
            buf.extend_from_slice(&argb.to_le_bytes());
        }
    }
}

/// Decode an `EXGR` tail prefix starting at its 4-byte magic, returning the decoded tail and the
/// exact number of bytes consumed. Returns `None` on mismatch, truncation, or invalid values.
pub fn decode_gradient_tail_prefix(bytes: &[u8]) -> Option<(GradientTail, usize)> {
    if bytes.len() < 13 {
        return None;
    }
    let mut at = 0usize;
    let take_u8 = |at: &mut usize| -> Option<u8> {
        let b = *bytes.get(*at)?;
        *at += 1;
        Some(b)
    };
    let take_u32 = |at: &mut usize| -> Option<u32> {
        let slice: [u8; 4] = bytes.get(*at..*at + 4)?.try_into().ok()?;
        *at += 4;
        Some(u32::from_le_bytes(slice))
    };
    let take_f32 = |at: &mut usize| -> Option<f32> { Some(f32::from_bits(take_u32(at)?)) };
    if take_u32(&mut at)? != GRADIENT_TAIL_MAGIC {
        return None;
    }
    let flags = take_u8(&mut at)?;
    if flags > 1 {
        return None;
    }
    let whole = flags != 0;
    let rem_count = take_u32(&mut at)? as usize;
    if rem_count > (bytes.len() - at) / 4 {
        return None;
    }
    let mut removals = Vec::with_capacity(rem_count);
    for _ in 0..rem_count {
        removals.push(take_u32(&mut at)?);
    }
    let upsert_count = take_u32(&mut at)? as usize;
    if upsert_count > (bytes.len() - at) / MIN_UPSERT_BYTES {
        return None;
    }
    let mut upserts = Vec::with_capacity(upsert_count);
    for _ in 0..upsert_count {
        let node = take_u32(&mut at)?;
        let start_x = take_f32(&mut at)?;
        let start_y = take_f32(&mut at)?;
        let end_x = take_f32(&mut at)?;
        let end_y = take_f32(&mut at)?;
        if ![start_x, start_y, end_x, end_y]
            .iter()
            .all(|v| v.is_finite())
        {
            return None;
        }
        let stop_count = take_u8(&mut at)? as usize;
        if !(2..=MAX_GRADIENT_STOPS).contains(&stop_count) || stop_count > (bytes.len() - at) / 8 {
            return None;
        }
        let mut stops = Vec::with_capacity(stop_count);
        let mut prev = 0.0f32;
        for _ in 0..stop_count {
            let pos = take_f32(&mut at)?;
            let argb = take_u32(&mut at)?;
            if !pos.is_finite() || !(0.0..=1.0).contains(&pos) || pos < prev {
                return None;
            }
            prev = pos;
            stops.push((pos, argb));
        }
        upserts.push(GradientTailRow {
            node,
            start_x,
            start_y,
            end_x,
            end_y,
            stops,
        });
    }
    Some((
        GradientTail {
            whole,
            removals,
            upserts,
        },
        at,
    ))
}

/// Decode an `EXGR` tail starting at its 4-byte magic. Returns `None` on mismatch or truncation.
pub fn decode_gradient_tail(bytes: &[u8]) -> Option<GradientTail> {
    decode_gradient_tail_prefix(bytes).map(|(tail, _)| tail)
}
