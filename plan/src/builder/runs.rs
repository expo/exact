//! Row runs shared by content, as the code pool shares bodies.
//!
//! Every reader reaches a run through its `(start, len)` span, and decoding
//! checks only that a span is in bounds, so a shared run is indistinguishable
//! from a copy.

use super::BodyHasher;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// The start of the first run appended with each content hash.
#[derive(Debug, Default)]
pub(super) struct Runs(HashMap<u64, u32, BuildHasherDefault<BodyHasher>>);

impl Runs {
    /// Where an equal run already starts in `rows`, else `run` appended now.
    /// `word` folds one row into the hash; a run whose hash names a
    /// different run is appended, not shared.
    pub(super) fn share<R: PartialEq>(
        &mut self,
        rows: &mut Vec<R>,
        run: Vec<R>,
        word: fn(&R) -> u64,
    ) -> u32 {
        let end = rows.len() as u32;
        if run.is_empty() {
            return end;
        }
        let mut hasher = BodyHasher::default();
        run.iter().for_each(|row| hasher.mix(word(row)));
        hasher.mix(run.len() as u64);
        let start = *self.0.entry(hasher.finish()).or_insert(end) as usize;
        if rows.get(start..start + run.len()) == Some(&run[..]) {
            return start as u32;
        }
        rows.extend(run);
        end
    }
}

/// Compact a range-referenced row table by folding shorter runs that already appear as
/// contiguous subruns of longer runs, in descending length order.
///
/// Memory and probe work are strictly bounded: each unique row hash keeps at most
/// `MAX_CANDIDATES` superrun indices (32), so the inverted index is O(total rows) and
/// never explodes on repeated common rows. Every reader still sees the exact same slice.
pub(super) fn compact_subruns<R: Clone + PartialEq>(
    rows: &mut Vec<R>,
    ranges: &mut [&mut (u32, u32)],
    word: fn(&R) -> u64,
) {
    const MAX_CANDIDATES: usize = 32;
    if rows.is_empty() || ranges.is_empty() {
        return;
    }
    // Collect unique non-empty `(start, len)` spans, longest first.
    let mut uniq: Vec<(u32, u32)> = ranges
        .iter()
        .filter_map(|r| (r.1 != 0).then_some(**r))
        .collect();
    if uniq.len() <= 1 {
        return;
    }
    uniq.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    uniq.dedup();

    // Count per-row-word frequency across unique runs to probe via the rarest element.
    let mut freq: HashMap<u64, u32, BuildHasherDefault<BodyHasher>> = HashMap::default();
    for &(start, len) in &uniq {
        let slice = &rows[start as usize..(start + len) as usize];
        for r in slice {
            *freq.entry(word(r)).or_insert(0) += 1;
        }
    }

    let mut new_rows: Vec<R> = Vec::with_capacity(rows.len());
    let mut kept_spans: Vec<(u32, u32)> = Vec::new();
    let mut inv: HashMap<u64, Vec<u32>, BuildHasherDefault<BodyHasher>> = HashMap::default();
    let mut remap: HashMap<(u32, u32), u32, BuildHasherDefault<BodyHasher>> = HashMap::default();

    for &(start, len) in &uniq {
        let slice = &rows[start as usize..(start + len) as usize];
        let mut rare_pos = 0usize;
        let mut rare_freq = u32::MAX;
        for (i, r) in slice.iter().enumerate() {
            let f = freq[&word(r)];
            if f < rare_freq {
                rare_freq = f;
                rare_pos = i;
            }
        }
        let rare_word = word(&slice[rare_pos]);
        let mut found = None;
        if let Some(cands) = inv.get(&rare_word) {
            'outer: for &ki in cands {
                let (ks, kl) = kept_spans[ki as usize];
                if kl < len {
                    continue;
                }
                let kslice = &new_rows[ks as usize..(ks + kl) as usize];
                let max_kp = kl as usize - len as usize + rare_pos;
                for kp in rare_pos..=max_kp {
                    if kslice[kp] != slice[rare_pos] {
                        continue;
                    }
                    let cand_start = kp - rare_pos;
                    if &kslice[cand_start..cand_start + len as usize] == slice {
                        found = Some(ks + cand_start as u32);
                        break 'outer;
                    }
                }
            }
        }
        let new_start = if let Some(at) = found {
            at
        } else {
            let ns = new_rows.len() as u32;
            let ki = kept_spans.len() as u32;
            new_rows.extend_from_slice(slice);
            kept_spans.push((ns, len));
            for r in slice {
                let list = inv.entry(word(r)).or_default();
                if list.len() < MAX_CANDIDATES && list.last() != Some(&ki) {
                    list.push(ki);
                }
            }
            ns
        };
        remap.insert((start, len), new_start);
    }

    if new_rows.len() < rows.len() {
        let end = new_rows.len() as u32;
        for r in ranges.iter_mut() {
            if r.1 == 0 {
                r.0 = r.0.min(end);
            } else if let Some(&ns) = remap.get(&**r) {
                r.0 = ns;
            }
        }
        *rows = new_rows;
    }
}
