//! A saved label can change a row's byte charge. Reconcile the mounted
//! children in their existing window, including any gaps between them.
use super::*;

impl List {
    fn replay(
        &self,
        program: &rows::Program<'_>,
        plan: &Plan,
        scope: &mut dyn Scope,
        live: &Instances<Value>,
        limit: usize,
    ) -> Result<Realized, Trap> {
        let children = self.mounted.iter().map(|m| m.child).collect();
        within(&self.site.frames, scope, |scope| {
            self.realize(
                children,
                self,
                program,
                plan,
                scope,
                &BTreeSet::new(),
                live,
                &LocalWrites::new(),
                true,
                limit,
            )
        })
    }

    pub(in crate::state) fn replay_single(
        &self,
        program: &rows::Program<'_>,
        plan: &Plan,
        scope: &mut dyn Scope,
        turn: &mut Turn<'_>,
        region: &MountedRegion,
    ) -> Result<RegionChange, rows::Failure> {
        let rows = self.replay(program, plan, scope, &region.live, MAX_STRING)?;
        let patch = self.clone().place(
            self,
            program,
            turn,
            region.position.parent,
            &region.live,
            rows,
        )?;
        Ok(RegionChange::Rows(Box::new(patch)))
    }
}

impl Windows {
    pub(in crate::state) fn row_window(&self, core: &CoreSession, slot: SlotId) -> Option<SlotId> {
        let window = self.owner(core, slot)?;
        window.list.mounts.live.get(&slot)?;
        self.registry.find(window.list.node_path())
    }
}

impl Sites<'_> {
    pub(in crate::state) fn replay(
        &mut self,
        plan: &Plan,
        scope: &mut dyn Scope,
        ids: &BTreeSet<SlotId>,
        outer: bool,
    ) -> Result<(), rows::Failure> {
        if outer {
            self.begin();
        } else {
            for &id in ids {
                self.landing
                    .budget
                    .remove(self.windows.get(id).unwrap().list.bytes)?;
            }
        }
        for &id in ids {
            let window = self.windows.get(id).unwrap();
            let list = &window.list;
            let rows = list.replay(
                &self.program,
                plan,
                scope,
                &window.live,
                self.landing.budget.remaining(),
            )?;
            let prepared = PreparedList {
                next: list.clone(),
                index_turn: None,
                work: (0, 0),
                enclosing_changed: true,
            };
            let edit = Pending::Edit(prepared, rows);
            if outer {
                // The outer walk charges the window when it reaches this port.
                self.preserved
                    .get_or_insert_with(Default::default)
                    .insert(list.site.node.clone(), edit);
            } else {
                self.landing.budget.charge(edit.bytes(), list.site.region)?;
                self.landing.scheduled.insert(id, edit);
            }
        }
        Ok(())
    }
}
