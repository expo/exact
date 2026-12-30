//! What an app does with a running world's places, through the session that every
//! host drives: it hands over a bundle, hears how each load ends, and its models
//! outlive the device.

use super::*;
use exact_game_session::{Origin, Session, Uploads};
use exact_gpu_device::PresentTarget;
use exact_gpu_wgpu::WgpuDevice;

fn lit_view(renderer: &mut Renderer) {
    renderer.add(Post::builtins().lit());
    renderer.light(ViewId(0));
}

struct App {
    session: Session,
    uploads: Uploads,
    gpu: WgpuDevice,
    generation: u32,
    submitted: u64,
}

impl App {
    fn new(plan: Plan) -> Self {
        let mut session = Session::new(1, 1);
        let origin = Origin::of::<Scene>(Identity::default(), data::encode(&plan), 1, lit_view);
        session.make(|| Ok(origin)).unwrap();
        let empty = catalogue(None, &[]).unwrap();
        let reserved = || ModelAssets::new(Shelf::default(), &empty)?.reserve(room());
        let uploads = if plan.moving {
            session.reserve(|renderer| {
                let solids = Solids::new().morphed_socket_models::<Turned>(reserved()?, 2, 8);
                let (solids, state) = solids.unwrap();
                renderer.add(solids);
                Ok(state)
            })
        } else {
            session.reserve(|renderer| {
                let assets = reserved()?;
                let mut solids = Solids::new();
                solids.cull();
                solids.models(assets.clone());
                renderer.add(solids);
                Ok(assets)
            })
        };
        let uploads = uploads.unwrap();
        session.attach(ViewId(0), [96.0, 64.0], 1.0).unwrap();
        let mut app = Self {
            session,
            uploads,
            gpu: device::device().expect("late models need an adapter"),
            generation: 1,
            submitted: 0,
        };
        // A step writes a part of a picture, so a load takes several frames.
        app.session.layer_bound(BOUND).unwrap();
        app.frame();
        app
    }
    fn load(&mut self, place: &str, model: Converted) -> Result<(), String> {
        let bundle = model.bundle().unwrap();
        let done = self.session.load_model(&mut self.uploads, place, &bundle);
        done.map_err(String::from)
    }
    fn unload(&mut self, place: &str) {
        let done = self.session.unload_model(&mut self.uploads, place);
        done.unwrap();
    }
    fn step(&mut self) -> Result<bool, String> {
        let done = self.session.step_model(&mut self.uploads);
        done.map_err(String::from)
    }
    fn draw(&mut self, frame: Frame) -> Vec<Vec<u8>> {
        self.submitted += 1;
        device::draw_after(&mut self.gpu, self.submitted, &[frame])
    }
    /// The next picture, once the device has what the session writes first.
    fn frame(&mut self) -> Vec<u8> {
        while !self.session.arrived() {
            let upload = self.session.upload().unwrap();
            self.draw(upload);
            self.session.advance(0).unwrap();
        }
        let (mut frame, _) = self.session.frame(ViewId(0), 1.0).unwrap();
        let last = frame.commands.pop();
        let Some(Command::Present {
            target: PresentTarget::Surface { texture, .. },
        }) = last
        else {
            panic!("a session's frame ends with its picture");
        };
        frame
            .commands
            .push(Command::ReadTexture { texture, into: 1 });
        self.draw(frame).remove(0)
    }
    /// The steps the oldest load takes, and the picture after its last one.
    fn finish(&mut self) -> (usize, Vec<u8>) {
        for steps in 1.. {
            let done = self.step().unwrap();
            let picture = self.frame();
            if done {
                return (steps, picture);
            }
        }
        unreachable!()
    }
    fn lose_the_device(&mut self) {
        self.gpu.simulate_loss();
        self.gpu.recover().unwrap();
        self.generation += 1;
        self.session.rebuild(self.generation).unwrap();
        while let Some(frame) = self.session.restore_models().unwrap() {
            self.draw(frame);
        }
    }
}

#[test]
fn an_app_fills_replaces_and_empties_a_place() {
    let mut app = App::new(Plan::default());
    app.load(LEFT, painted(LEFT, 0)).unwrap();
    let (steps, first) = app.finish();
    assert!(steps > 1, "the picture takes more than one step");
    same(
        &first,
        &made(Plan::default(), &[painted(LEFT, 0)]),
        "a load",
    );
    assert!(!app.uploads.loading());

    // A refusal says what is short, and the model stays.
    let large = converted(LEFT, &upload(512, 0));
    let refused = app.load(LEFT, large).unwrap_err();
    assert_eq!(
        refused,
        "E0532: the model needs 1 colour layers of 512 pixels, and its place has 0; fix: load a smaller model, or reserve more in `LateModels`"
    );
    let unknown = app.load("uploads/other.glb", plain(LEFT)).unwrap_err();
    assert!(unknown.starts_with("E0530: the game reserves no place"));
    let mut damaged = painted(LEFT, 1).bundle().unwrap();
    *damaged.last_mut().unwrap() ^= 1;
    let damaged = app.session.load_model(&mut app.uploads, LEFT, &damaged);
    assert!(String::from(damaged.unwrap_err()).starts_with("E0533: the upload is refused (E08"));
    assert!(!app.uploads.loading());
    same(&app.frame(), &first, "a place whose load was refused");

    // Two loads for one place: the first ends with a refusal, the second is shown.
    app.load(LEFT, painted(LEFT, 1)).unwrap();
    app.load(LEFT, plain(LEFT)).unwrap();
    assert!(app.step().unwrap_err().starts_with("E0534: another load"));
    let (_, second) = app.finish();
    same(
        &second,
        &made(Plan::default(), &[plain(LEFT)]),
        "a replacement",
    );

    app.unload(LEFT);
    assert_eq!(lit(&app.frame()), 0, "an empty place draws nothing");
}

#[test]
fn an_animated_place_takes_models_that_move_and_keeps_them() {
    let plan = Plan {
        moving: true,
        ..Plan::default()
    };
    let mut app = App::new(plan);
    app.load(RIGHT, plain(RIGHT)).unwrap();
    app.finish();
    for model in [arm(LEFT), smiling(LEFT)] {
        let expected = made(plan, &[model.clone(), plain(RIGHT)]);
        app.load(LEFT, model).unwrap();
        same(&app.finish().1, &expected, "a model that moves");
        app.lose_the_device();
        same(&app.frame(), &expected, "after a lost device");
    }
    app.unload(LEFT);
    assert_eq!(lit(&app.frame()), 0, "what was attached went too");
}

/// The device goes before each step of a load, and after the last.
#[test]
fn models_come_back_after_a_lost_device() {
    let both = made(Plan::default(), &[painted(LEFT, 0), plain(RIGHT)]);
    let mut app = App::new(Plan::default());
    app.load(RIGHT, plain(RIGHT)).unwrap();
    app.finish();
    app.load(LEFT, painted(LEFT, 0)).unwrap();
    let steps = app.finish().0;
    for lost in 0..=steps {
        app.unload(LEFT);
        app.load(LEFT, painted(LEFT, 0)).unwrap();
        for _ in 0..lost {
            app.step().unwrap();
            app.frame();
        }
        app.lose_the_device();
        if app.uploads.loading() {
            app.finish();
        }
        same(
            &app.frame(),
            &both,
            &format!("a device lost after {lost} steps"),
        );
    }
}
