//! Morph weights mixed beside the poses, linked only by a producer whose layer
//! is [`Morphed`].

use super::joint_layer::{At, Before, Interval, Key};
use super::*;
use crate::MorphWeights;
use exact_game_asset::animation::{AnimatedModel, CurveKey};
use exact_game_asset::morph::MorphModel;
use exact_game_clips::curves::{blend, sample};
use exact_game_clips::{Interp, Kind};
use exact_game_core::math::Vec3;
use std::ops::Range;

/// The weights in one matrix row.
const ROW: usize = 12;

/// A model's targets, once it has arrived.
#[derive(Clone, Default)]
pub struct Targets {
    /// The weights' names, sorted, each with its weight.
    names: Vec<(String, u16)>,
    defaults: Vec<f32>,
    /// Each clip and its curve for every weight; empty where no clip has one.
    clips: Vec<(u64, Vec<Vec<CurveKey>>)>,
}
impl Targets {
    fn named(&self, name: &str) -> &[(String, u16)] {
        let first = self.names.partition_point(|n| *n.0 < *name);
        let named = &self.names[first..];
        &named[..named.partition_point(|n| n.0 == name)]
    }
    /// What the clips give a weight, or its default.
    fn played(&self, weight: usize, playing: &[InPlay<'_>]) -> f32 {
        let mut values = [([0.0; 4], 0.0, false); 3];
        let mut n = 0;
        for entry in playing.iter().filter(|e| e.weight > 0.0) {
            let clip = self.clips.iter().find(|c| c.0 == entry.clip.id);
            let Some(keys) = clip.map(|c| &c.1[weight]).filter(|k| !k.is_empty()) else {
                continue;
            };
            let position = entry.position.min(u64::from(entry.clip.length) << 16);
            let key = |i: usize| unpack(keys[i]);
            if let Some((value, step)) = sample(Kind::Number, keys.len(), key, position) {
                values[n] = (value, entry.weight, step);
                n += 1;
            }
        }
        blend(Kind::Number, &values[..n]).map_or(self.defaults[weight], |v| v[0])
    }
}

fn unpack(k: CurveKey) -> exact_game_clips::Key {
    exact_game_clips::Key {
        tick: k.tick,
        value: k.value,
        interp: match k.interpolation {
            0 => Interp::Step,
            1 => Interp::Linear,
            _ => Interp::Cubic {
                out: k.out,
                into: k.into,
            },
        },
    }
}

/// A look's weights, and those of the owner's model: `None` where it names none.
#[derive(Clone)]
struct Named {
    look: MorphWeights,
    weights: Vec<Option<f32>>,
    unknown: bool,
}
impl Named {
    fn resolve(&mut self, targets: &Targets) {
        self.weights.clear();
        self.weights.resize(targets.defaults.len(), None);
        self.unknown = false;
        for (name, value) in &self.look.0 {
            let named = targets.named(name);
            self.unknown |= named.is_empty();
            for (_, weight) in named.iter().filter(|_| value.is_finite()) {
                self.weights[usize::from(*weight)] = Some(*value);
            }
        }
    }
}

#[derive(Clone)]
struct Row {
    key: Key,
    weights: Interval<Named>,
    /// The owner's model has arrived with targets.
    morphs: bool,
}

/// The layer of a producer that draws [`MorphWeights`], from
/// [`Solids::morphed_models`] or [`Solids::morphed_socket_models`]. `T` is
/// [`Turned`] for one that draws [`crate::JointTurns`] too.
#[derive(Clone, Default)]
pub struct Morphed<T = ()> {
    turns: T,
    rows: Vec<Row>,
    synced: Vec<Key>,
    models: Vec<Targets>,
    /// Each model's first storage word, weights and words, from the catalogue.
    places: Vec<[u32; 3]>,
    /// The matrix rows of the most weights a catalogued model has.
    own_rows: u32,
}

impl<T> Morphed<T> {
    fn at(&self, key: At<'_>) -> Result<usize, usize> {
        self.rows
            .binary_search_by(|row| (row.key.0, &row.key.1).cmp(&key))
    }
    /// The storage words of these vertices' deltas; none for a model without targets.
    fn deltas(&self, model: usize, [first, count]: [u32; 2], storage: &[u8]) -> Range<u32> {
        let [table, weights, _] = self.places[model];
        if weights == 0 {
            return 0..0;
        }
        let of = |vertex| word(storage, table + 1 + vertex);
        of(first)..of(first + count)
    }
}

fn word(storage: &[u8], at: u32) -> u32 {
    let at = at as usize * 4;
    u32::from_le_bytes(storage[at..at + 4].try_into().expect("a storage word"))
}

impl<T: Layer> Layer for Morphed<T> {
    const ENABLED: bool = true;
    const MORPHS: bool = true;
    /// The targets, and the device words after the one that names their row.
    type Opened = (Targets, Vec<u8>);
    fn register(&self, r: &mut Registrar<'_>) {
        self.turns.register(r);
        r.look::<MorphWeights>();
        r.shader_part(24, &[1]);
    }
    fn sync(&mut self, c: &Changes<'_>, scope: Option<ViewId>) {
        self.turns.sync(c, scope);
        self.synced.clear();
        self.synced.extend_from_slice(self.turns.synced());
        for (owner, look) in c.of::<MorphWeights>() {
            let key = (scope, owner.clone());
            self.synced.push(key.clone());
            let at = self.at((scope, owner));
            let Some(look) = look else {
                if let Ok(at) = at {
                    self.rows.remove(at);
                }
                continue;
            };
            let now = Named {
                look: look.clone(),
                weights: Vec::new(),
                unknown: false,
            };
            match at {
                Ok(at) => {
                    let same = |a: &Named, b: &Named| a.look == b.look;
                    self.rows[at]
                        .weights
                        .set(now, c.tick(), c.starts_over(), same);
                }
                Err(at) => self.rows.insert(
                    at,
                    Row {
                        key,
                        weights: Interval::new(now, c.tick()),
                        morphs: false,
                    },
                ),
            }
        }
    }
    fn synced(&self) -> &[Key] {
        &self.synced
    }
    fn resolve(&mut self, key: At<'_>, model: usize, record: Option<AnimatedModel<'_>>) {
        self.turns.resolve(key, model, record);
        let Ok(at) = self.at(key) else { return };
        let (row, targets) = (&mut self.rows[at], &self.models[model]);
        row.morphs = !targets.defaults.is_empty();
        row.weights.now.resolve(targets);
        if let Before::Other(before) = &mut row.weights.before {
            before.resolve(targets);
        }
    }
    fn turn(&mut self, key: At<'_>, tick: Tick) -> Option<[bool; 2]> {
        let turned = self.turns.turn(key, tick);
        let Ok(at) = self.at(key) else { return turned };
        let row = &mut self.rows[at];
        let [retired, moving] = row.weights.turn(tick).map(|now| now && row.morphs);
        let [turn_retired, turning] = turned.unwrap_or_default();
        Some([retired || turn_retired, moving || turning])
    }
    fn apply(&mut self, key: At<'_>, phase: f32, poses: &mut [Pose]) {
        self.turns.apply(key, phase, poses);
    }
    fn errors(&self, key: At<'_>, arrived: bool) -> impl Iterator<Item = &'static str> {
        let row = self.at(key).ok().map(|at| &self.rows[at]);
        let morphs = row.filter(|row| row.morphs).map(|row| &row.weights.now);
        let value = |n: &Named| n.look.0.iter().any(|w| !w.1.is_finite());
        let faults = [
            (
                row.is_some_and(|row| !row.morphs) && arrived,
                "A-morph-targets",
            ),
            (morphs.is_some_and(|n| n.unknown), "A-morph-name"),
            (morphs.is_some_and(value), "A-morph-value"),
        ];
        self.turns.errors(key, arrived).chain(
            faults
                .into_iter()
                .filter_map(|(found, code)| found.then_some(code)),
        )
    }
    fn split<'a>(
        rows: &'a mut [Matrix],
        model: AnimatedModel<'_>,
    ) -> (&'a mut [Matrix], &'a mut [Matrix]) {
        rows.split_at_mut(model.joint_count() as usize)
    }
    fn reserve(&mut self, models: &[[u32; 2]], first: u32) -> Option<(u32, u32)> {
        self.models = vec![Targets::default(); models.len()];
        let (mut rows, mut end) = (0, first);
        for &[weights, words] in models {
            self.places.push([end, weights, words]);
            // The word before a model's own names the row of its first weight.
            let own = if weights == 0 {
                0
            } else {
                words.checked_add(1)?
            };
            end = end.checked_add(own)?;
            rows = rows.max(weights.div_ceil(ROW as u32));
        }
        self.own_rows = rows;
        // A payload names a word as a number with 24 whole bits.
        (end < 1 << 24 || end == first).then_some((rows, end))
    }
    fn own_rows(&self) -> u32 {
        self.own_rows
    }
    fn admit(&self, a: &mut Arrival, digest: u64, bytes: Vec<u8>) -> Result<(), Missed> {
        a.morphed_record(digest, bytes)
    }
    fn open(
        &self,
        model: usize,
        bytes: &mut Vec<u8>,
    ) -> Result<(Vec<Matrix>, Self::Opened), Refused> {
        let [first, weights, words] = self.places[model];
        if bytes[5] != 3 {
            return if weights == 0 {
                Ok(Default::default())
            } else {
                Err(Refused::Unlike)
            };
        }
        let m = MorphModel::read(bytes)?;
        if [m.weight_count(), m.words()] != [weights, words] {
            return Err(Refused::Unlike);
        }
        let mut targets = Targets::default();
        let mut rows = vec![Matrix([[0.0; 4]; 3]); (weights as usize).div_ceil(ROW)];
        for i in 0..weights {
            let w = m.weight(i).ok_or(Refused::Index)?;
            targets.names.push((w.name.into(), i as u16));
            targets.defaults.push(w.default);
            rows[i as usize / ROW].0.as_flattened_mut()[i as usize % ROW] = w.default;
        }
        targets.names.sort_unstable();
        for i in 0..m.motion.clip_count() {
            let clip = m.motion.clip(i).ok_or(Refused::Index)?;
            let curves: Vec<Vec<_>> = (0..weights).map(|w| m.keys(i, w).collect()).collect();
            if curves.iter().any(|c| !c.is_empty()) {
                targets.clips.push((clip.id, curves));
            }
        }
        let vertices = m.motion.geometry.counts()[0];
        let deltas = first + 1 + vertices + 1;
        let mut storage = Vec::with_capacity(words as usize * 4);
        storage.extend(deltas.to_le_bytes());
        for v in 0..vertices {
            let end = m.vertex(v).ok_or(Refused::Index)?.end;
            storage.extend((deltas + end * 5).to_le_bytes());
        }
        storage.extend(m.deltas());
        *bytes = m.record.to_vec();
        Ok((rows, (targets, storage)))
    }
    fn hold(&mut self, model: usize, (targets, words): Self::Opened, row: u32, storage: &mut [u8]) {
        if words.is_empty() {
            return;
        }
        let at = self.places[model][0] as usize * 4;
        storage[at..at + 4].copy_from_slice(&row.to_le_bytes());
        storage[at + 4..at + 4 + words.len()].copy_from_slice(&words);
        self.models[model] = targets;
    }
    fn replace(&mut self, model: usize, counts: [u32; 2]) {
        self.models[model] = Targets::default();
        self.places[model][1..].copy_from_slice(&counts);
    }
    fn weigh(
        &self,
        key: At<'_>,
        model: usize,
        phase: f32,
        playing: &[InPlay<'_>],
        rows: &mut [Matrix],
    ) {
        let targets = &self.models[model];
        let look = self.at(key).ok().map(|at| &self.rows[at].weights);
        for i in 0..targets.defaults.len() {
            let mut value = None;
            let mut played = || *value.get_or_insert_with(|| targets.played(i, playing));
            let mut of = |n: &Named| {
                n.weights
                    .get(i)
                    .copied()
                    .flatten()
                    .unwrap_or_else(&mut played)
            };
            let mixed = match look {
                None => played(),
                Some(look) => {
                    let now = of(&look.now);
                    match look.before.other().filter(|_| phase < 1.0) {
                        Some(before) => {
                            let from = of(before);
                            from + (now - from) * phase
                        }
                        None => now,
                    }
                }
            };
            rows[i / ROW].0.as_flattened_mut()[i % ROW] = mixed;
        }
    }
    fn targets(&self, model: usize, vertices: [u32; 2], storage: &[u8]) -> u32 {
        if self.deltas(model, vertices, storage).is_empty() {
            0
        } else {
            self.places[model][0]
        }
    }
    fn moved(
        &self,
        (model, vertex): (usize, u32),
        weights: &[Matrix],
        storage: &[u8],
        at: Vec3,
    ) -> Vec3 {
        let deltas = self.deltas(model, [vertex, 1], storage).step_by(5);
        deltas.fold(at, |at, delta| {
            let [x, y, z] = [0, 1, 2].map(|i| f32::from_bits(word(storage, delta + i)));
            let weight = (word(storage, delta + 4) >> 16) as usize;
            let weight = weights[weight / ROW].0.as_flattened()[weight % ROW];
            at + Vec3::new(x, y, z) * weight
        })
    }
    #[cfg(not(exact_baked_shaders))]
    fn text(text: &mut String) {
        use exact_game_core::data::{find, Replaced};
        let at = find(text, "struct AnimatedMatrix").expect("animated vertex");
        let deform = text
            .split_off(at)
            .replaced("values: array<AnimatedWeight>", "values: array<u32>")
            .replaced(
                "animated_weights.values[u32(binding.z) + vertex]",
                "animated_weight(u32(binding.z) + vertex)",
            )
            .replaced(
                "let p = vec4f(position, 1.0);",
                "let morphed = morph_vertex(first, u32(binding.w), vertex, position, normal);\nlet p = vec4f(morphed.position, 1.0);",
            )
            .replaced("* normal.", "* morphed.normal.");
        text.push_str(&deform);
        text.push_str(crate::text::shader!("morph.wgsl"));
    }
}

impl Solids {
    /// [`Self::animated_models`] that also draws the models' morph targets and
    /// [`MorphWeights`] looks, and with [`Turned`] as `T` their
    /// [`crate::JointTurns`]. List [`crate::morph_list`] in the game's
    /// registration. `rows` counts nodes and joints alone.
    pub fn morphed_models<T: Layer>(
        self,
        assets: impl Into<ModelAssets>,
        instances: u32,
        rows: u32,
    ) -> Result<(Solids<crate::Animated>, AnimationState<Morphed<T>>), &'static str> {
        self.build_models(assets.into(), instances, rows, |p| p)
    }
}
