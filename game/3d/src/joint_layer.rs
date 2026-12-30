//! Joint turns applied between sampling and composition, linked only by
//! `AnimationState::joint_turns`.

use super::*;
use crate::{JointTurn, JointTurns};
use exact_game_asset::animation::AnimatedModel;
use exact_game_core::math::{Lerp, Quat};

type Key = (Option<ViewId>, Owner);

/// What the evaluator asks of the turns, so an animated producer without them
/// links none of their code.
pub(super) trait Layer {
    fn register(&self, r: &mut Registrar<'_>);
    /// Takes the changed looks.
    fn sync(&mut self, c: &Changes<'_>, scope: Option<ViewId>);
    /// The owners whose looks the last sync took.
    fn synced(&self) -> &[Key];
    /// Finds the named nodes in the owner's model.
    fn resolve(&mut self, key: &Key, model: usize, record: Option<AnimatedModel<'_>>);
    /// Retires an interval that ended before `tick`. `None` without turns, else
    /// whether one was retired and whether one is still moving. Tick 0 retires none.
    fn turn(&mut self, key: &Key, tick: Tick) -> Option<[bool; 2]>;
    fn apply(&mut self, key: &Key, phase: f32, poses: &mut [Pose]);
    fn error(&self, key: &Key, arrived: bool) -> Option<&'static str>;
}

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

/// An owner's turns at the last two ticks; no `before` when both are the same.
struct Row {
    key: Key,
    before: Option<Vec<Turn>>,
    now: Vec<Turn>,
    tick: Tick,
    model: usize,
    motion: bool,
}

#[derive(Default)]
pub(super) struct Turns {
    rows: Vec<Row>,
    synced: Vec<Key>,
    from: Vec<Quat>,
}

impl Turns {
    fn at(&self, key: &Key) -> Result<usize, usize> {
        self.rows.binary_search_by(|row| row.key.cmp(key))
    }
    fn set(&mut self, key: Key, look: &JointTurns, tick: Tick, restart: bool) {
        let at = self.at(&key);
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
                    before: None,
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
                    row.before = None;
                } else if tick > row.tick {
                    let same = old.iter().map(|t| &t.look).eq(&look.0);
                    row.before = (!same).then_some(old);
                }
                row.tick = tick;
            }
        }
    }
}

impl Layer for Turns {
    fn register(&self, r: &mut Registrar<'_>) {
        r.look::<JointTurns>();
    }
    fn sync(&mut self, c: &Changes<'_>, scope: Option<ViewId>) {
        self.synced.clear();
        for (owner, look) in c.of::<JointTurns>() {
            let key = (scope, owner.clone());
            self.synced.push(key.clone());
            match (look, self.at(&key)) {
                (Some(look), _) => self.set(key, look, c.tick(), c.starts_over()),
                (None, Ok(at)) => drop(self.rows.remove(at)),
                (None, Err(_)) => {}
            }
        }
    }
    fn synced(&self) -> &[Key] {
        &self.synced
    }
    fn resolve(&mut self, key: &Key, model: usize, record: Option<AnimatedModel<'_>>) {
        let Ok(at) = self.at(key) else { return };
        let row = &mut self.rows[at];
        let kept = std::mem::replace(&mut row.model, model) == model;
        row.motion = record.is_some();
        for turn in row.before.iter_mut().flatten().chain(&mut row.now) {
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
    fn turn(&mut self, key: &Key, tick: Tick) -> Option<[bool; 2]> {
        let at = self.at(key).ok()?;
        let row = &mut self.rows[at];
        let mut retired = false;
        if tick > row.tick {
            row.tick = tick;
            retired = row.before.take().is_some();
        }
        Some([retired, row.before.is_some()])
    }
    fn apply(&mut self, key: &Key, phase: f32, poses: &mut [Pose]) {
        let Ok(at) = self.at(key) else { return };
        let row = &self.rows[at];
        let before = row.before.as_deref().filter(|_| phase < 1.0);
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
    fn error(&self, key: &Key, arrived: bool) -> Option<&'static str> {
        let row = &self.rows[self.at(key).ok()?];
        if !row.motion {
            return arrived.then_some("A-joint-motion");
        }
        let invalid = row.now.iter().any(|turn| !turn.valid());
        let absent = row.now.iter().any(|turn| turn.node == Some(None));
        absent
            .then_some("A-joint-name")
            .or(invalid.then_some("A-joint-value"))
    }
}

impl AnimationState {
    /// Draws the [`JointTurns`] looks of this producer's models. Call it before
    /// the renderer is given the producer, and list [`crate::joint_list`] in the
    /// game's registration.
    pub fn joint_turns(&self) {
        let mut p = self.0.borrow_mut();
        assert!(
            p.pipelines.is_empty(),
            "A-joint-order: call joint_turns() before Renderer::add"
        );
        p.turns = Some(Box::new(Turns::default()));
        p.evaluator = Palettes::evaluate_with::<true>;
    }
}

impl Palettes {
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
            if let Some(turns) = &mut self.turns {
                turns.apply(&instance.key, phase, &mut self.scratch);
            }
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
        let mut turns = Turns::default();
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
