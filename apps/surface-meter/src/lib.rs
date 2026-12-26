//! A level meter: one green bar, as wide as the level that the canvas passes.
#![forbid(unsafe_code)]

use exact_gpu_surface::*;

pub struct Meter {
    level: f32,
    bar: Option<VertexBuffer>,
}

impl Surface for Meter {
    const ARGS: &'static [Arg] = &[Arg::number("level")];
    const PIPELINES: &'static [Pipeline] = &[Pipeline {
        wgsl: wgsl!("bar.wgsl"),
        vertex: "corner",
        fragment: "fill",
        instance: &[VertexFormat::Float32x4, VertexFormat::Unorm8x4],
        bindings: &[],
        topology: Topology::TriangleStrip,
        blend: Blend::Over,
    }];

    fn new(_cx: &mut Cx) -> Result<Self, Refusal> {
        Ok(Self {
            level: 0.0,
            bar: None,
        })
    }

    fn device(&mut self, gpu: &mut Gpu<'_>) -> Result<(), Refusal> {
        self.bar = Some(gpu.vertex_buffer(20)?);
        Ok(())
    }

    fn args(&mut self, args: &Args, _cx: &mut Cx) -> Result<(), Refusal> {
        self.level = args.number("level")? as f32;
        Ok(())
    }

    fn input(&mut self, input: Input<'_>, cx: &mut Cx) {
        match input {
            Input::Pointer(p) if p.phase == Phase::Down => {
                // A tap that finds the queue full is not worth waiting for.
                let _ = cx.send("tap");
            }
            _ => {}
        }
    }

    fn draw(&mut self, _view: &View, gpu: &mut Gpu<'_>) -> Result<Next, Refusal> {
        let bar = self.bar.ok_or("device runs before draw")?;
        // The corners in clip space, then the colour.
        let mut one = Vec::with_capacity(20);
        for edge in [-1.0, -1.0, self.level * 2.0 - 1.0, 1.0] {
            one.extend(edge.to_le_bytes());
        }
        one.extend([40, 180, 90, 255]);
        gpu.write(bar, 0, &one)?;
        gpu.pass([0.8, 0.8, 0.8, 1.0], |pass| {
            pass.pipeline(0);
            pass.vertices(bar);
            pass.draw(4, 1);
        })?;
        Ok(Next::Rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn stage(level: f64) -> Stage<Meter> {
        let mut stage = Stage::new().unwrap();
        stage.args(&level_args(level)).unwrap();
        stage.run(Duration::from_secs(1)).unwrap();
        stage
    }
    fn level_args(level: f64) -> Args {
        Args::default().with_number("level", level)
    }

    #[test]
    fn a_new_level_moves_the_bar_once() {
        let mut stage = stage(0.25);
        stage.args(&level_args(0.75)).unwrap();
        stage.run(Duration::from_secs(60)).unwrap();
        let frames = stage.frames();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[1].bytes[8..12], 0.5f32.to_le_bytes());
    }

    #[test]
    fn a_tap_reaches_the_app() {
        let mut stage = stage(0.25);
        let (phase, at) = (Phase::Down, [1.0; 2]);
        stage.input(Input::Pointer(Pointer { phase, at }));
        assert_eq!(stage.message().as_deref(), Some("tap"));
        assert_eq!(stage.message(), None);
    }
}
