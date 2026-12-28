use super::*;

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// Drains queued `postMessage(text, target)` commands in FIFO order (`LLP 1221.000` D4.3).
    pub fn take_surface_messages(&mut self) -> Vec<crate::SurfaceMessage> {
        core::mem::take(&mut self.window.surface_messages)
    }

    /// The arguments that a mounted canvas passes its surface now: for each its name, its type
    /// and its value, each a little-endian `u32` length and that many bytes.
    #[cfg(not(exact_core_no_std))]
    pub fn surface_args(&self, node: u32, generation: u32) -> Option<Vec<u8>> {
        let session = self.session.as_ref()?;
        let slot = session.shown_target(&self.view.numbers, node, generation)?;
        let shown = session.evaluate_canvas_surfaces(&[slot], &self.surface_names());
        let (.., names, values) = shown.into_iter().find(|(canvas, ..)| *canvas == slot)?;
        Some(Self::surface_fields(&names, &values))
    }

    #[cfg(not(exact_core_no_std))]
    fn surface_names(&self) -> alloc::collections::BTreeSet<String> {
        let surfaces = self.plan.surfaces.iter();
        surfaces.map(|s| self.plan.str(s.name).to_owned()).collect()
    }

    /// Each mounted canvas that names a surface, in document order: its node, its generation, the
    /// name, and what [`surface_args`](Self::surface_args) answers for it.
    #[cfg(not(exact_core_no_std))]
    pub fn shown_surfaces(&self) -> Vec<(u32, u32, String, Vec<u8>)> {
        let Some(session) = self.session.as_ref() else {
            return Vec::new();
        };
        let roots = &self.view.sites.roots;
        let shown = session.evaluate_canvas_surfaces(roots, &self.surface_names());
        let reader = session.reader();
        let rows = shown.into_iter().filter_map(|(slot, name, names, values)| {
            let held = self.view.numbers.held(slot);
            let node = held.or_else(|| reader.number(slot))?;
            let generation = self.node_generation(node)?;
            Some((
                node,
                generation,
                name,
                Self::surface_fields(&names, &values),
            ))
        });
        rows.collect()
    }

    #[cfg(not(exact_core_no_std))]
    fn surface_fields(names: &[String], values: &[Value]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, value) in names.iter().zip(values) {
            let number;
            let (kind, value): (&str, &[u8]) = match value {
                Value::Number(n) => {
                    number = n.to_le_bytes();
                    ("number", &number)
                }
                Value::Bool(value) => ("boolean", if *value { &[1] } else { &[0] }),
                Value::Option(_) => ("value that may be absent", &[]),
                Value::List(_) => ("list", &[]),
                Value::Record(_) => ("record", &[]),
                value => match value.as_str() {
                    Some(text) => ("string", text.as_bytes()),
                    None => ("unit", &[]),
                },
            };
            for field in [name.as_bytes(), kind.as_bytes(), value] {
                out.extend((field.len() as u32).to_le_bytes());
                out.extend(field);
            }
        }
        out
    }

    /// The name that a mounted canvas gives its surface.
    #[cfg(not(exact_core_no_std))]
    pub fn surface_name(&self, node: u32, generation: u32) -> Option<&str> {
        let session = self.session.as_ref()?;
        let slot = session.shown_target(&self.view.numbers, node, generation)?;
        let surface = self.plan.node(session.node_site(slot)?).surface?;
        Some(self.plan.str(self.plan.surface(surface).name))
    }

    /// The directions of a scroll that `touch-action` leaves to the page when it starts on a
    /// mounted canvas: 1 for left and right, plus 2 for up and down.
    #[cfg(not(exact_core_no_std))]
    pub fn surface_pans(&self, node: u32, generation: u32) -> Option<u32> {
        let session = self.session.as_ref()?;
        let slot = session.shown_target(&self.view.numbers, node, generation)?;
        let bindings = self.plan.node(session.node_site(slot)?).bindings;
        let action = bindings.iter().map(|id| self.plan.binding(id)).find(|b| {
            b.kind == exact_plan::BindingKind::Style
                && b.id == exact_core_plan::vocab::StyleId::TouchAction as u16
        })?;
        match exact_core_plan::literal_value(&self.plan, &action)?.as_str()? {
            "auto" => Some(3),
            "pan-x" => Some(1),
            "pan-y" => Some(2),
            // The canvas around the surface knows the direction.
            action if cfg!(exact_android_canvas) => {
                let open = exact_core_plan::presentation::open_pans(action)?;
                Some(u32::from(open & 3 != 0) | u32::from(open & 12 != 0) << 1)
            }
            _ => None,
        }
    }

    /// Pops the oldest queued `postMessage(text, target)` command in FIFO order.
    pub fn pop_surface_message(&mut self) -> Option<crate::SurfaceMessage> {
        if self.window.surface_messages.is_empty() {
            None
        } else {
            Some(self.window.surface_messages.remove(0))
        }
    }

    /// Update or clear one `exactSurface(name)` JSON record.
    ///
    /// Security invariants (LLP 1183.011 / LLP 1230 D8):
    /// - Refuses payloads over `MAX_SURFACE_BYTES` (16 MiB) before copying `json`.
    /// - When the active plan does not declare `exactSurface(name)`, ignores the update
    ///   with zero allocation / copy (unread records are not stored).
    /// - Validates JSON syntax, duplicate-key refusal, and schema conformance before storing,
    ///   preserving the previously committed record on refusal.
    pub fn set_surface_record(&mut self, name: &str, json: Option<&str>) -> Verdict {
        if !DATA {
            return Verdict::Dropped;
        }
        if let Some(text) = json {
            if text.len() > exact_core_plan::host_facts::MAX_SURFACE_BYTES {
                return Verdict::AppRefused;
            }
        }
        if !exact_core_plan::host_facts::plan_reads_surface(self.plan.as_ref(), name) {
            return Verdict::Accepted;
        }
        if let Some(text) = json {
            if !exact_core_plan::host_facts::validate_surface_record(self.plan.as_ref(), name, text)
            {
                return Verdict::AppRefused;
            }
        }
        self.update_host_facts(|facts| match json {
            Some(text) => {
                facts.surfaces.insert(name.into(), text.into());
            }
            None => {
                facts.surfaces.remove(name);
            }
        })
    }
}
