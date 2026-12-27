//! Tells an element with an `intersect` action when it enters or leaves its viewport.
use super::{Action, Backend, Target};
use exact_core_engine::{Intersection, Observer};
use std::collections::{HashMap, HashSet};

fn key(observer: &Observer) -> (u32, u32) {
    (observer.node, observer.generation)
}

/// What each shown element was last told.
#[derive(Default)]
pub(in crate::desktop) struct Watch {
    scene: Option<(u64, u64)>,
    observers: Vec<Observer>,
    told: HashMap<(u32, u32), Intersection>,
}

impl Watch {
    /// A handler can move or remove the next observer. If it changes the scene,
    /// measure the remaining elements when their new frame is on screen.
    pub fn report(&mut self, host: &mut impl Backend, active: u64) -> Result<(), String> {
        let surface = host.surface();
        let scene = surface.view.snapshot;
        let shown = Some((scene.header.session, scene.header.revision));
        if self.scene != shown {
            self.scene = shown;
            self.observers = surface.engine.intersection_observers(scene);
            let mounted: HashSet<_> = self.observers.iter().map(key).collect();
            self.told.retain(|told, _| mounted.contains(told));
        }
        for observer in &self.observers {
            let surface = host.surface();
            let scene = surface.view.snapshot;
            let covered = |id| surface.nav.covered(scene, id);
            let size = surface.view.size;
            let Some(now) = (surface.engine).intersection(scene, observer, size, covered) else {
                continue;
            };
            let same = |was: &Intersection| (was.root, was.inside) == (now.root, now.inside);
            if !self.told.get(&key(observer)).is_some_and(same) {
                let target = Target {
                    visit: active,
                    node: observer.node,
                    generation: observer.generation,
                };
                host.input(Action::Intersect(target, now))?;
                self.told.insert(key(observer), now);
                if host.stale() {
                    break;
                }
            }
        }
        Ok(())
    }
}
