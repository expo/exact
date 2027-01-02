//! What an input does to a field, a dialog or a control of the shown page.
use super::*;

impl Display {
    #[cfg(feature = "commands")]
    pub(super) fn dialog(
        &self,
        engine: &mut Collecting,
        button: Option<(Target, &str)>,
        name: &str,
        release: Option<exact_engine_api::MouseRelease>,
    ) -> Result<(), String> {
        let Some(dialog) = self.companion.dialog(name) else {
            return Ok(());
        };
        let generation = self
            .scene
            .item(dialog)
            .ok_or("Missing dialog")?
            .node
            .generation;
        let (node, stamp) = button
            .map(|(t, _)| (t.node, t.generation))
            .unwrap_or((dialog, generation));
        let input = exact_engine_api::DialogInput {
            release,
            dialog,
            generation,
            name: name.into(),
            command: button.map(|(_, action)| action.into()),
            top: self.companion.open_modals.last().cloned(),
        };
        let target = Target {
            visit: 0,
            node,
            generation: stamp,
        };
        self.shown_field(engine, target, FieldAction::Dialog(Box::new(input)))
    }

    pub(super) fn field(
        &self,
        engine: &mut Collecting,
        target: Target,
        action: FieldAction,
    ) -> Result<(), String> {
        if !engine.engine().terminal_handles_field(target.node, &action) {
            return Ok(());
        }
        self.shown_field(engine, target, action)
    }

    pub(super) fn shown_field(
        &self,
        engine: &mut Collecting,
        target: Target,
        action: FieldAction,
    ) -> Result<(), String> {
        self.shown(
            engine,
            target.generation,
            Event::Field {
                node: target.node,
                action,
            },
        )
    }

    pub(super) fn shown(
        &self,
        engine: &mut Collecting,
        generation: u32,
        event: Event,
    ) -> Result<(), String> {
        let identity = self.identity.ok_or("Missing collection presentation")?;
        match engine.post_shown(identity, self.scene.header.revision, generation, event) {
            Verdict::Queued => Ok(()),
            why => Err(format!("Collection field action refused: {why:?}")),
        }
    }

    #[cfg(feature = "commands")]
    pub(in crate::desktop) fn pick_files(
        &mut self,
        engine: &mut Collecting,
        target: Target,
        wire: Option<&str>,
    ) -> Result<bool, String> {
        if !engine.engine().posted_is_empty() {
            return Ok(false);
        }
        let before = engine.next_turn_index();
        self.shown_field(engine, target, FieldAction::Files(wire.map(str::to_owned)))?;
        // run() can return an unrelated timer refusal. Only this input's
        // recorded disposition permits the worker to publish the copies.
        engine.run();
        let accepted = accepted(engine, target.node, before);
        if accepted
            && self.media.is_none()
            && engine
                .engine()
                .plan()
                .nodes
                .iter()
                .any(|n| n.node_type == exact_schema::NodeType::Image as u8)
        {
            self.media = Some(Box::default());
        }
        Ok(accepted)
    }
}
