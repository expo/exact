//! Tells an element with an `intersect` action when it enters or leaves its viewport.
use super::{Surface, Target};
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
    /// The elements that crossed an edge since the last call, and each new one.
    pub fn crossings(&mut self, surface: &Surface<'_>, active: u64) -> Vec<(Target, Intersection)> {
        let scene = surface.view.snapshot;
        let shown = Some((scene.header.session, scene.header.revision));
        if self.scene != shown {
            self.scene = shown;
            self.observers = surface.engine.intersection_observers(scene);
            let mounted: HashSet<_> = self.observers.iter().map(key).collect();
            self.told.retain(|told, _| mounted.contains(told));
        }
        let mut crossings = Vec::new();
        for observer in &self.observers {
            let covered = |id| surface.nav.covered(scene, id);
            let size = surface.view.size;
            let Some(now) = (surface.engine).intersection(scene, observer, size, covered) else {
                continue;
            };
            let same = |was: &Intersection| (was.root, was.inside) == (now.root, now.inside);
            if !self.told.get(&key(observer)).is_some_and(same) {
                self.told.insert(key(observer), now);
                let target = Target {
                    visit: active,
                    node: observer.node,
                    generation: observer.generation,
                };
                crossings.push((target, now));
            }
        }
        crossings
    }
}
