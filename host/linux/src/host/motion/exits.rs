//! A removed subtree paints over the children of its surviving parent. Only the
//! pixels join the live frame, so no input or accessibility target survives.
use super::*;
use exact_core_engine::TerminalCompanion;
use exact_scene::Snapshot;
use std::sync::Arc;

pub(crate) struct Picture {
    pub scene: Snapshot,
    pub companion: TerminalCompanion,
    pub effects: HashMap<u32, Effect>,
}

pub(crate) struct Leaving {
    pub picture: Arc<Picture>,
    pub id: u32,
    pub parent: u32,
    pub effect: Effect,
    pub key: u64,
    end: f64,
    origin: [f64; 2],
    size: [f32; 2],
    fill: u32,
}

struct Ready {
    origin: [f64; 2],
    size: [f32; 2],
    fill: u32,
}

#[derive(Default)]
pub(super) struct Exits {
    picture: Option<Arc<Picture>>,
    ready: Vec<(u64, Ready)>,
    pub leaving: Vec<Leaving>,
}

pub(super) fn name(companion: &TerminalCompanion, id: u32) -> Option<&str> {
    companion
        .node(id)?
        .motion
        .as_ref()?
        .exit
        .as_deref()
        .filter(|text| *text != "none")
}

impl Exits {
    pub(super) fn remember(&mut self, key: u64, origin: [f64; 2], size: [f32; 2], fill: u32) {
        self.ready.push((key, Ready { origin, size, fill }));
    }

    pub(super) fn save(
        &mut self,
        scene: &Snapshot,
        companion: &TerminalCompanion,
        effects: &HashMap<u32, Effect>,
    ) {
        if self.ready.is_empty() {
            self.picture = None;
        } else if self
            .picture
            .as_ref()
            .is_none_or(|p| p.scene.header.revision != scene.header.revision)
        {
            self.picture = Some(Arc::new(Picture {
                scene: scene.clone(),
                companion: companion.clone(),
                effects: effects.clone(),
            }));
        } else if let Some(picture) = self.picture.as_mut().and_then(Arc::get_mut) {
            picture.effects.clone_from(effects);
        }
    }

    pub(super) fn next(&self) -> Option<f64> {
        self.leaving.iter().map(|l| l.end).reduce(f64::min)
    }
}

impl Motion {
    pub(crate) fn leaving(&self) -> &[Leaving] {
        self.exits.as_ref().map_or(&[], |e| &e.leaving)
    }

    pub(super) fn leave(
        &mut self,
        scene: &Snapshot,
        plan: &Plan,
        density: (f32, f32),
    ) -> Result<bool, String> {
        let Some(exits) = self.exits.as_mut() else {
            return Ok(false);
        };
        let engine = &mut self.engine;
        let stays = |old: &Picture, id| {
            let generation = |s: &Snapshot| s.item(id).map(|i| i.node.generation);
            generation(scene) == generation(&old.scene)
        };
        let mut redraw = !exits.leaving.is_empty();
        exits.leaving.retain(|l| {
            if !engine.is_still() && l.end > engine.now() && stays(&l.picture, l.parent) {
                return true;
            }
            engine.remove(l.key);
            self.lists.remove(&l.key);
            if let Some(ends) = &mut self.ends {
                if l.end > engine.now() {
                    ends.cut(l.key);
                }
            }
            false
        });
        if let Some(old) = &exits.picture {
            // The motion walk visits the last child first.
            for (key, ready) in exits.ready.drain(..).rev() {
                let id = key as u32;
                let Some(parent) = old.scene.parent(id) else {
                    continue;
                };
                if engine.is_still() || stays(old, id) || !stays(old, parent) {
                    continue;
                }
                let animation = name(&old.companion, id)
                    .and_then(|text| exact_core_plan::named_animations(plan, text))
                    .ok_or("cannot read -exact-exit-animation")?;
                let before = self
                    .ends
                    .as_ref()
                    .map(|_| tracks(engine, key, &SLOTS, self.lists.get(&key)));
                let end = engine
                    .play_exit(key, &animation)
                    .map_err(|why| format!("exit: {why:?}"))?;
                if end <= engine.now() {
                    continue;
                }
                if let (Some(ends), Some(before)) = (&mut self.ends, before) {
                    ends.change(
                        key,
                        before,
                        tracks(engine, key, &SLOTS, self.lists.get(&key)),
                    );
                }
                exits.leaving.push(Leaving {
                    picture: old.clone(),
                    id,
                    parent,
                    key,
                    end,
                    effect: Effect::default(),
                    origin: ready.origin,
                    size: ready.size,
                    fill: ready.fill,
                });
                redraw = true;
            }
        }
        for l in &mut exits.leaving {
            let list = self.lists.get_mut(&l.key).map(|track| {
                track.present(engine);
                track.sample(engine, l.key).matrix()
            });
            l.effect = sample_effect(engine, l.key, l.size, l.origin, l.fill, list, density);
        }
        Ok(redraw)
    }
}
