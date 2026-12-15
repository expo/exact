use super::*;

impl<E: Carries + crate::Resolved + crate::Provenance> State<E> {
    fn test_node(&mut self, target: &str) -> Result<u32, String> {
        let found = self.engine.sync(Question::Find {
            test_id: target.into(),
        });
        self.absorb(None);
        match found {
            Ok(Answered::Node(Some(node))) => Ok(node),
            Ok(Answered::Node(None)) => Err(format!("no node has test ID {target:?}")),
            _ => Err(format!("could not resolve test ID {target:?}")),
        }
    }

    pub(super) fn disabled(&mut self, target: &str) -> Result<bool, String> {
        let node = self.test_node(target)?;
        self.engine
            .resolved()?
            .and_then(|scene| scene.items.into_iter().find(|item| item.node.node == node))
            .map(|item| item.node.flags & exact_scene::flag::DISABLED != 0)
            .ok_or_else(|| format!("{target:?} is missing from the scene"))
    }

    pub(super) fn layout(&mut self, measures: &[(String, String)]) -> Result<Vec<f64>, String> {
        let mut nodes = Vec::with_capacity(measures.len());
        for (target, _) in measures {
            nodes.push(self.test_node(target)?);
        }
        let tables = self
            .engine
            .resolved()?
            .ok_or("open the app before reading layout")?;
        let mut producer = exact_scene::Producer::new(1, 1)?;
        producer.walked(tables)?;
        let scene = producer.snapshot();
        nodes
            .into_iter()
            .zip(measures)
            .map(|(node, (target, dimension))| {
                let (x, y, w, h) = scene
                    .window_frame(node)
                    .ok_or_else(|| format!("{target:?} has no layout box"))?;
                if scene.navigation_covered(node) {
                    return Err(format!("{target:?} is covered by another route"));
                }
                let [x, y, w, h] = [x, y, w, h].map(f64::from);
                Ok(match dimension.as_str() {
                    "width" => w,
                    "height" => h,
                    "x" | "left" => x,
                    "y" | "top" => y,
                    "right" => x + w,
                    "bottom" => y + h,
                    "centerX" => x + w / 2.,
                    "centerY" => y + h / 2.,
                    "baseline" => {
                        y + f64::from(
                            scene.text_baseline(node).ok_or_else(|| {
                                format!("{target:?} has no reported text baseline")
                            })?,
                        )
                    }
                    _ => return Err(format!("unknown layout measurement {dimension:?}")),
                })
            })
            .collect()
    }
}
