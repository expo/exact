//! Joint turns applied between sampling and composition, linked only by a
//! producer whose layer is [`Turned`].

use super::*;
use crate::{JointTurn, JointTurns};
use exact_game_asset::animation::AnimatedModel;
use exact_game_core::math::{Lerp, Quat};

type Key = (Option<ViewId>, Owner);
type At<'a> = (Option<ViewId>, &'a Owner);

/// What the evaluator asks of the turns. The unit layer has none, and its calls
/// compile to nothing.
pub trait Layer: Default + 'static {
    const ENABLED: bool = false;
    fn register(&self, _: &mut Registrar<'_>) {}
    /// Takes the changed looks.
    fn sync(&mut self, _: &Changes<'_>, _: Option<ViewId>) {}
    /// The owners whose looks the last sync took.
    fn synced(&self) -> &[Key] {
        &[]
    }
    /// Finds the named nodes in the owner's model.
    fn resolve(&mut self, _: At<'_>, _model: usize, _: Option<AnimatedModel<'_>>) {}
    /// Retires an interval that ended before the tick. `None` without turns, else
    /// whether one was retired and whether one is still moving. Tick 0 retires none.
    fn turn(&mut self, _: At<'_>, _: Tick) -> Option<[bool; 2]> {
        None
    }
    fn apply(&mut self, _: At<'_>, _phase: f32, _: &mut [Pose]) {}
    fn errors(&self, _: At<'_>, _arrived: bool) -> impl Iterator<Item = &'static str> {
        std::iter::empty()
    }
}
impl Layer for () {}

#[derive(Clone)]
struct Turn {
    look: JointTurn,
    /// The node of that name once looked up in the model, `None` inside if absent.
    node: Option<Option<u32>>,
}
impl Turn {
    fn valid(&self) -> bool {
        let squared = self.look.rotation.dot(self.look.rotation);
        squared.is_finite()
            && squared >= Quat::MIN_UNIT_SQUARED
            && (0.0..=1.0).contains(&self.look.weight)
    }
    fn node(&self) -> Option<usize> {
        self.node
            .flatten()
            .filter(|_| self.valid())
            .map(|n| n as usize)
    }
    fn over(&self, base: Quat) -> Quat {
        let rotation = self.look.rotation.unit();
        let whole = if self.look.replaces {
            rotation
        } else {
            base * rotation
        };
        base.lerp(whole, self.look.weight)
    }
}

/// The turns an interval starts from.
#[derive(Clone)]
enum Before {
    /// None: the look was added, or the history started over.
    Cut,
    /// Those of its end.
    Same,
    Other(Vec<Turn>),
}
impl Before {
    fn other(&self) -> Option<&[Turn]> {
        match self {
            Self::Other(turns) => Some(turns),
            _ => None,
        }
    }
}

/// An owner's turns at the last two ticks.
#[derive(Clone)]
struct Row {
    key: Key,
    before: Before,
    now: Vec<Turn>,
    tick: Tick,
    model: usize,
    motion: bool,
}

/// The layer of a producer that draws [`JointTurns`], from [`Solids::turned_models`]
/// or [`Solids::turned_socket_models`].
#[derive(Clone, Default)]
pub struct Turned {
    rows: Vec<Row>,
    synced: Vec<Key>,
    from: Vec<Quat>,
}

impl Turned {
    fn at(&self, key: At<'_>) -> Result<usize, usize> {
        self.rows
            .binary_search_by(|row| (row.key.0, &row.key.1).cmp(&key))
    }
    fn set(&mut self, key: Key, look: &JointTurns, tick: Tick, restart: bool) {
        let at = self.at((key.0, &key.1));
        let old = at.ok().map_or(&[][..], |i| &self.rows[i].now);
        let now: Vec<_> = look
            .0
            .iter()
            .map(|turn| Turn {
                look: turn.clone(),
                node: old
                    .iter()
                    .find(|old| old.look.joint == turn.joint)
                    .and_then(|old| old.node),
            })
            .collect();
        match at {
            Err(at) => self.rows.insert(
                at,
                Row {
                    key,
                    before: Before::Cut,
                    now,
                    tick,
                    model: usize::MAX,
                    motion: false,
                },
            ),
            Ok(at) => {
                let row = &mut self.rows[at];
                let old = std::mem::replace(&mut row.now, now);
                if restart || tick < row.tick {
                    row.before = Before::Cut;
                } else if tick > row.tick || matches!(row.before, Before::Same) {
                    row.before = Before::Other(old);
                }
                let before = row.before.other();
                if before.is_some_and(|turns| turns.iter().map(|t| &t.look).eq(&look.0)) {
                    row.before = Before::Same;
                }
                row.tick = tick;
            }
        }
    }
}

impl Layer for Turned {
    const ENABLED: bool = true;
    fn register(&self, r: &mut Registrar<'_>) {
        r.look::<JointTurns>();
    }
    fn sync(&mut self, c: &Changes<'_>, scope: Option<ViewId>) {
        self.synced.clear();
        for (owner, look) in c.of::<JointTurns>() {
            let key = (scope, owner.clone());
            self.synced.push(key.clone());
            match (look, self.at((scope, owner))) {
                (Some(look), _) => self.set(key, look, c.tick(), c.starts_over()),
                (None, Ok(at)) => drop(self.rows.remove(at)),
                (None, Err(_)) => {}
            }
        }
    }
    fn synced(&self) -> &[Key] {
        &self.synced
    }
    fn resolve(&mut self, key: At<'_>, model: usize, record: Option<AnimatedModel<'_>>) {
        let Ok(at) = self.at(key) else { return };
        let row = &mut self.rows[at];
        let kept = std::mem::replace(&mut row.model, model) == model;
        row.motion = record.is_some();
        let before = match &mut row.before {
            Before::Other(turns) => &mut turns[..],
            _ => &mut [],
        };
        for turn in before.iter_mut().chain(&mut row.now) {
            if !kept {
                turn.node = None;
            }
            if let (None, Some(record)) = (turn.node, record) {
                turn.node = Some(
                    (0..record.node_count())
                        .find(|&n| record.node(n).is_some_and(|n| n.name == turn.look.joint)),
                );
            }
        }
    }
    fn turn(&mut self, key: At<'_>, tick: Tick) -> Option<[bool; 2]> {
        let at = self.at(key).ok()?;
        let row = &mut self.rows[at];
        let mut retired = false;
        if tick > row.tick {
            row.tick = tick;
            retired = std::mem::replace(&mut row.before, Before::Same)
                .other()
                .is_some();
        }
        Some([retired, row.before.other().is_some()])
    }
    fn apply(&mut self, key: At<'_>, phase: f32, poses: &mut [Pose]) {
        let Ok(at) = self.at(key) else { return };
        let row = &self.rows[at];
        let before = row.before.other().filter(|_| phase < 1.0);
        if let Some(before) = before {
            self.from.clear();
            self.from.extend(poses.iter().map(|pose| pose.rotation));
            for (turn, node) in before.iter().filter_map(|t| Some((t, t.node()?))) {
                self.from[node] = turn.over(self.from[node]);
            }
        }
        for (turn, node) in row.now.iter().filter_map(|t| Some((t, t.node()?))) {
            poses[node].rotation = turn.over(poses[node].rotation);
        }
        for node in before
            .into_iter()
            .flatten()
            .chain(&row.now)
            .filter_map(Turn::node)
            .filter(|_| before.is_some())
        {
            poses[node].rotation = self.from[node].lerp(poses[node].rotation, phase);
            // A joint named again is already mixed.
            self.from[node] = poses[node].rotation;
        }
    }
    fn errors(&self, key: At<'_>, arrived: bool) -> impl Iterator<Item = &'static str> {
        let row = self.at(key).ok().map(|at| &self.rows[at]);
        let motion = row.is_some_and(|row| row.motion);
        let any = |fault: fn(&Turn) -> bool| motion && row.is_some_and(|r| r.now.iter().any(fault));
        [
            (row.is_some() && !motion && arrived, "A-joint-motion"),
            (any(|turn| turn.node == Some(None)), "A-joint-name"),
            (any(|turn| !turn.valid()), "A-joint-value"),
        ]
        .into_iter()
        .filter_map(|(found, code)| found.then_some(code))
    }
}

impl Solids {
    /// [`Self::animated_models`] that also draws the models' [`JointTurns`] looks.
    /// List [`crate::joint_list`] in the game's registration.
    pub fn turned_models<A: Into<ModelAssets>>(
        self,
        assets: A,
        instances: u32,
        rows: u32,
    ) -> Result<(Solids<crate::Animated>, AnimationState<Turned>), &'static str> {
        self.build_models(assets.into(), instances, rows, |p| p)
    }
}

impl<L: Layer> Palettes<L> {
    /// Turns the rest pose of an instance whose clips give it none. `phase_key`
    /// tells the phases of its interval apart, as the evaluator's does.
    pub(super) fn turn_rest(&mut self, i: usize, phase: f32, phase_key: u32) {
        let instance = self.instances[i].as_mut().expect("live instance");
        let key = (instance.revision, phase_key);
        let Some(record) = &self.models[instance.model].record else {
            return;
        };
        if instance.sampled == Some(key) {
            return;
        }
        let model = record.view();
        self.scratch
            .resize(model.node_count() as usize, Pose::IDENTITY);
        let (worlds, palette) = instance.rows.split_at_mut(model.node_count() as usize);
        let result = sample_nodes(model, &[], 0, &mut self.scratch).and_then(|_| {
            let key = (instance.scope, &instance.owner);
            self.turns.apply(key, phase, &mut self.scratch);
            compose(model, &self.scratch, worlds, palette)
        });
        if result.is_err() {
            instance.rows.clone_from(&self.models[instance.model].rest);
        }
        instance.sampled = Some(key);
        #[cfg(debug_assertions)]
        {
            self.work.composed += u64::from(model.joint_count());
            self.work.nodes += u64::from(model.node_count());
        }
        self.dirty(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_name_keeps_its_node_when_an_earlier_one_leaves() {
        let look = |names: &[&'static str]| {
            JointTurns(
                names
                    .iter()
                    .map(|&n| JointTurn::add(n, Quat::IDENTITY))
                    .collect(),
            )
        };
        let mut turns = Turned::default();
        let arm = exact_game_core::Entity {
            index: 0,
            generation: 0,
        };
        let key = (None, Owner::Entity(arm));
        turns.set(key.clone(), &look(&["neck", "head"]), Tick(1), false);
        turns.rows[0].now[1].node = Some(Some(4));
        turns.set(key, &look(&["head", "jaw"]), Tick(2), false);
        let nodes = turns.rows[0].now.iter().map(|turn| turn.node);
        assert!(nodes.eq([Some(Some(4)), None]));
    }
}
