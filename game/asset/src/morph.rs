//! Model version 3: an animated model and its morph targets (LLP 1183.007 L6).
//!
//! The bake writes it only for a model with targets. All numbers are little
//! endian. The 40-byte header is `EXAR`, kind 5, version 3, two zero bytes; u32
//! counts at offsets 8..32 are the wrapped record's bytes, weights, deltas,
//! curves, keys, and name bytes; offsets 32..40 are zero. Sections follow: a
//! complete version-2 record; 16-byte weights; one u32 per geometry vertex and
//! one more, the first delta of each vertex and the end of the last; 20-byte
//! deltas; 8-byte curves (one per weight per clip, or none without keys);
//! 20-byte keys; UTF-8 names. No section has implicit padding.
//!
//! Weight: one target of one node's mesh. Its node, name start/length, default
//! value. Delta: position xyz, then the normal's change xyz halved as signed
//! normalized 16-bit integers, and the weight it follows (u16), in weight order
//! within a vertex. A vertex holds only the targets that move it. Curve: first
//! key/count. Key: tick, interpolation (0 step, 1 linear, 2 cubic), value,
//! outgoing tangent and next key's incoming tangent.

use crate::animation::{AnimatedModel, CurveKey};
use crate::model::MAX_BYTES;
use crate::record::u32_at;
use crate::Refused;

/// The most weights, over all of a model's nodes.
pub const WEIGHTS: usize = 1024;
/// A delta's bytes, in the record and in the device's storage.
pub const DELTA: usize = 20;
const HEADER: usize = 40;

/// One target of a node's mesh, named as the model file names it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weight<'a> {
    pub node: u32,
    pub name: &'a str,
    pub default: f32,
}

/// What a target adds to a vertex at weight 1, in the node's space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Delta {
    pub position: [f32; 3],
    /// Half the change of the normal.
    pub normal: [i16; 3],
    pub weight: u16,
}

/// A checked model with targets, borrowing all sections.
#[derive(Clone, Copy, Debug)]
pub struct MorphModel<'a> {
    pub motion: AnimatedModel<'a>,
    /// The wrapped version-2 record.
    pub record: &'a [u8],
    sections: [&'a [u8]; 6],
}

/// The animated or rigid record in a model of any version, checking a version 3.
pub fn motion(bytes: &[u8]) -> Result<&[u8], Refused> {
    match bytes.get(5) {
        Some(3) => MorphModel::read(bytes).map(|m| m.record),
        _ => Ok(bytes),
    }
}

impl<'a> MorphModel<'a> {
    /// Refuses damaged fields, ranges, references and non-finite data before use.
    pub fn read(bytes: &'a [u8]) -> Result<Self, Refused> {
        if bytes.len() < HEADER {
            return Err(Refused::Short);
        }
        if bytes[..4] != *b"EXAR" {
            return Err(Refused::Magic);
        }
        if bytes[4] != 5 {
            return Err(Refused::Kind);
        }
        if bytes[5] != 3 {
            return Err(Refused::Version);
        }
        if bytes[6..8] != [0; 2] || bytes[32..40] != [0; 8] {
            return Err(Refused::Field);
        }
        let [inner, weights, deltas, curves, keys, names] =
            std::array::from_fn(|i| u32_at(bytes, 8 + i * 4) as usize);
        let end = HEADER.checked_add(inner).ok_or(Refused::Length)?;
        let record = bytes.get(HEADER..end).ok_or(Refused::Length)?;
        if record.get(5) != Some(&2) {
            return Err(Refused::Version);
        }
        let motion = AnimatedModel::read(record)?;
        if weights == 0 || weights > WEIGHTS {
            return Err(Refused::Bound);
        }
        let each = motion.clip_count() as usize * weights;
        if curves != 0 && curves != each || (curves == 0) != (keys == 0) {
            return Err(Refused::Length);
        }
        let sizes = [
            weights as u64 * 16,
            (u64::from(motion.geometry.counts()[0]) + 1) * 4,
            deltas as u64 * DELTA as u64,
            curves as u64 * 8,
            keys as u64 * 20,
            names as u64,
        ];
        let total = end as u64 + sizes.iter().sum::<u64>();
        if total != bytes.len() as u64 || total > MAX_BYTES as u64 {
            return Err(Refused::Length);
        }
        let mut at = end;
        let sections = sizes.map(|n| {
            let b = &bytes[at..at + n as usize];
            at += n as usize;
            b
        });
        let model = Self {
            motion,
            record,
            sections,
        };
        model.check()?;
        Ok(model)
    }
    pub fn weight_count(self) -> u32 {
        (self.sections[0].len() / 16) as u32
    }
    pub fn delta_count(self) -> u32 {
        (self.sections[2].len() / DELTA) as u32
    }
    /// The 4-byte words a device holds for the targets: the vertices' first
    /// deltas, then the deltas.
    pub fn words(self) -> u32 {
        ((self.sections[1].len() + self.sections[2].len()) / 4) as u32
    }
    pub fn weight(self, i: u32) -> Option<Weight<'a>> {
        let b = self.sections[0].get(i as usize * 16..)?.get(..16)?;
        let start = u32_at(b, 4) as usize;
        let end = start.checked_add(u32_at(b, 8) as usize)?;
        Some(Weight {
            node: u32_at(b, 0),
            name: std::str::from_utf8(self.sections[5].get(start..end)?).ok()?,
            default: float(b, 12),
        })
    }
    /// The deltas of a geometry vertex.
    pub fn vertex(self, i: u32) -> Option<core::ops::Range<u32>> {
        let b = self.sections[1].get(i as usize * 4..)?.get(..8)?;
        Some(u32_at(b, 0)..u32_at(b, 4))
    }
    pub fn delta(self, i: u32) -> Option<Delta> {
        let b = self.sections[2].get(i as usize * DELTA..)?.get(..DELTA)?;
        let short = |at: usize| [b[at], b[at + 1]];
        Some(Delta {
            position: std::array::from_fn(|j| float(b, j * 4)),
            normal: std::array::from_fn(|j| i16::from_le_bytes(short(12 + j * 2))),
            weight: u16::from_le_bytes(short(18)),
        })
    }
    /// The deltas as the record holds them.
    pub fn deltas(self) -> &'a [u8] {
        self.sections[2]
    }
    /// A clip's keys for a weight, none if it leaves the weight alone. The value
    /// and tangents are in the first lane.
    pub fn keys(self, clip: u32, weight: u32) -> impl ExactSizeIterator<Item = CurveKey> + 'a {
        let row = clip as usize * self.weight_count() as usize + weight as usize;
        let (first, count) = self.sections[3]
            .get(row * 8..)
            .and_then(|b| b.get(..8))
            .map_or((0, 0), |b| (u32_at(b, 0) as usize, u32_at(b, 4) as usize));
        let keys = self.sections[4];
        (first..first + count).map(move |i| {
            let b = &keys[i * 20..i * 20 + 20];
            let lane = |at| [float(b, at), 0.0, 0.0, 0.0];
            CurveKey {
                tick: u32_at(b, 0),
                interpolation: u32_at(b, 4),
                value: lane(8),
                out: lane(12),
                into: lane(16),
            }
        })
    }
    fn check(self) -> Result<(), Refused> {
        let mut name = 0;
        for i in 0..self.weight_count() {
            let w = self.weight(i).ok_or(Refused::Field)?;
            if w.node >= self.motion.node_count() {
                return Err(Refused::Index);
            }
            if !w.default.is_finite() || u32_at(self.sections[0], i as usize * 16 + 4) != name {
                return Err(Refused::Field);
            }
            name += w.name.len() as u32;
        }
        if name as usize != self.sections[5].len() {
            return Err(Refused::Length);
        }
        let mut next = 0;
        for v in 0..self.motion.geometry.counts()[0] {
            let deltas = self.vertex(v).ok_or(Refused::Length)?;
            if deltas.start != next || deltas.end < next || deltas.end > self.delta_count() {
                return Err(Refused::Order);
            }
            next = deltas.end;
            let mut last = None;
            for i in deltas {
                let d = self.delta(i).ok_or(Refused::Length)?;
                if u32::from(d.weight) >= self.weight_count() {
                    return Err(Refused::Index);
                }
                if last.is_some_and(|last| last >= d.weight) {
                    return Err(Refused::Order);
                }
                if !d.position.iter().all(|f| f.is_finite()) {
                    return Err(Refused::Field);
                }
                last = Some(d.weight);
            }
        }
        if next != self.delta_count() {
            return Err(Refused::Length);
        }
        let mut next = 0;
        let count = self.sections[4].len() / 20;
        for (row, curve) in self.sections[3].as_chunks::<8>().0.iter().enumerate() {
            let [first, keys] = [0, 4].map(|at| u32_at(curve, at) as usize);
            if first != next || keys > count - next {
                return Err(Refused::Order);
            }
            let end = first + keys;
            next = end;
            let (clip, weight) = (
                row as u32 / self.weight_count(),
                row as u32 % self.weight_count(),
            );
            let length = self.motion.clip(clip).ok_or(Refused::Index)?.length;
            let mut last = None;
            for key in self.keys(clip, weight) {
                if last.is_some_and(|last| last >= key.tick) || key.tick > length {
                    return Err(Refused::Order);
                }
                last = Some(key.tick);
                let values = [key.value[0], key.out[0], key.into[0]];
                if key.interpolation > 2
                    || !values.iter().all(|f| f.is_finite())
                    || (key.interpolation < 2 && values[1..] != [0.0; 2])
                {
                    return Err(Refused::Field);
                }
            }
        }
        (next == count).then_some(()).ok_or(Refused::Length)
    }
}

fn float(b: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(b, at))
}

/// What the bake adds to an animated record.
pub struct Targets<'a> {
    pub weights: &'a [Weight<'a>],
    /// Every geometry vertex's deltas, in weight order.
    pub vertices: &'a [Vec<Delta>],
    /// One curve per weight per clip, in clip order; none without keys.
    pub curves: &'a [Vec<CurveKey>],
}

/// Writes version 3 around a version-2 record and opens it again.
pub fn write(record: &[u8], targets: Targets<'_>) -> Result<Vec<u8>, Refused> {
    let Targets {
        weights,
        vertices,
        curves,
    } = targets;
    let deltas: usize = vertices.iter().map(Vec::len).sum();
    let keys: usize = curves.iter().map(Vec::len).sum();
    let curves = if keys == 0 { &[] } else { curves };
    let names: usize = weights.iter().map(|w| w.name.len()).sum();
    let counts = [
        record.len(),
        weights.len(),
        vertices.len() + 1,
        deltas,
        curves.len(),
        keys,
        names,
    ];
    let size = counts
        .iter()
        .zip([1, 16, 4, DELTA, 8, 20, 1])
        .try_fold(HEADER, |s, (n, w)| s.checked_add(n.checked_mul(w)?))
        .filter(|s| *s <= MAX_BYTES)
        .ok_or(Refused::Bound)?;
    let mut out = Vec::with_capacity(size);
    let word = |out: &mut Vec<u8>, n: u32| out.extend(n.to_le_bytes());
    out.extend(b"EXAR\x05\x03\0\0");
    for n in [
        record.len(),
        weights.len(),
        deltas,
        curves.len(),
        keys,
        names,
        0,
        0,
    ] {
        word(&mut out, n as u32);
    }
    out.extend(record);
    let mut first = 0;
    for w in weights {
        let length = w.name.len() as u32;
        for n in [w.node, first, length, w.default.to_bits()] {
            word(&mut out, n);
        }
        first += length;
    }
    first = 0;
    word(&mut out, first);
    for deltas in vertices {
        first += deltas.len() as u32;
        word(&mut out, first);
    }
    for d in vertices.iter().flatten() {
        d.position.iter().for_each(|f| out.extend(f.to_le_bytes()));
        d.normal.iter().for_each(|n| out.extend(n.to_le_bytes()));
        out.extend(d.weight.to_le_bytes());
    }
    first = 0;
    for curve in curves {
        word(&mut out, first);
        word(&mut out, curve.len() as u32);
        first += curve.len() as u32;
    }
    for k in curves.iter().flatten() {
        word(&mut out, k.tick);
        word(&mut out, k.interpolation);
        for f in [k.value[0], k.out[0], k.into[0]] {
            out.extend(f.to_le_bytes());
        }
    }
    for w in weights {
        out.extend(w.name.as_bytes());
    }
    MorphModel::read(&out)?;
    Ok(out)
}
