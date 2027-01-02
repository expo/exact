//! A game that looks around with the pointer, for the tests here and for
//! `host/linux/trials/gtk/pointer_test.py`. M opens its menu, which needs the pointer itself. H asks
//! the page to hide the canvas, and P pauses the game for good. The record has how far the game turned
//! and how often the main button, H and Escape went down, and goes to standard error too.
use exact_game_2d::{Atlas, Shape, Sprites};
use exact_game_core::math::{Pose, Vec3};
use exact_game_core::*;
use exact_game_hosted::{exact_game_host::Refusal, HostedWorld};
use exact_game_input::Bindings;
use exact_game_session::{Origin, Renderer, Session};
use exact_gpu_device::Capabilities;
use std::io::Write;

#[derive(Clone, Copy, Debug, Default, PartialEq, Data)]
pub struct Args {
    pub paused: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Data)]
pub struct Eye {
    pub turned: [f32; 2],
    pub shots: u32,
    pub hides: u32,
    pub escapes: u32,
    pub menu: bool,
    pub paused: bool,
}
components! {
    saved: [Eye],
}

pub struct Look;
impl Game for Look {
    type Args = Args;
    fn registration() -> Registration {
        Registration::new()
            .hz(60)
            .pause("paused")
            .list(list())
            .list(exact_game_2d::list())
            .list(exact_game_render_core::list())
    }
    fn setup(world: &mut World, _: &Args) {
        world.spawn((Eye::default(), Transform(Pose::IDENTITY)));
    }
    fn tick(world: &mut World, input: &Input, _: &Args) {
        let player = input.player(Player(0));
        let [x, y] = player.axis("look");
        let keys = ["shoot", "hide", "escape", "menu", "pause"];
        let [shot, hide, escape, menu, pause] = keys.map(|key| player.pressed(key));
        if [x, y] == [0.0; 2] && ![shot, hide, escape, menu, pause].contains(&true) {
            return;
        }
        let eye = world.query::<&Eye>().iter().next().map(|(e, _)| e).unwrap();
        let mut now = world.require_mut::<Eye>(eye);
        now.turned = [now.turned[0] + x, now.turned[1] + y];
        now.shots += u32::from(shot);
        now.hides += u32::from(hide);
        now.escapes += u32::from(escape);
        now.paused |= pause;
        now.menu ^= menu;
        let turned = now.turned[0];
        drop(now);
        world.require_mut::<Transform>(eye).0.translation =
            Vec3::new((turned / 400.0).sin(), 0.0, 0.0);
    }
    fn view(read: &Read, view: &mut ViewTick) {
        view.camera(Camera::new(Pose::IDENTITY, Lens::orthographic(4.0)));
        read.query::<&Eye>().for_each_entity(|entity, _| {
            view.look(entity, Shape::circle(0.5, [252, 106, 68, 255]));
        });
    }
}

pub fn producers(renderer: &mut Renderer) {
    renderer.add(Sprites::new(Atlas::flat(1, 1, &[[255; 4]])).shapes());
}

fn bindings(menu: bool) -> Bindings {
    let mut keys = Bindings::new();
    for (action, control) in [
        ("menu", "KeyM"),
        ("hide", "KeyH"),
        ("pause", "KeyP"),
        ("escape", "Escape"),
        ("shoot", "MouseLeft"),
    ] {
        keys.bind_action(Player(0), action, control).unwrap();
    }
    if !menu {
        keys.bind_axis(Player(0), "look", "PointerMotion", Default::default())
            .unwrap();
    }
    keys
}

pub fn hosted_world(_: &str, bundle: Option<&[u8]>) -> Result<HostedWorld, Refusal> {
    world(bundle, Capabilities::default(), false)
}

pub fn world(
    bundle: Option<&[u8]>,
    capabilities: Capabilities,
    eager: bool,
) -> Result<HostedWorld, Refusal> {
    let refused = |why: exact_game_session::Refusal| Refusal(why.to_string());
    let mut session = Session::new(0, 0);
    if bundle.is_some() {
        session.record_shader_selections().map_err(Refusal)?;
    }
    let identity = Identity {
        logic: 1,
        content: 0,
    };
    let start = Origin::of::<Look>(identity, data::encode(&Args::default()), 1, producers);
    let renderer = move |generation, lifetime| {
        let mut renderer = Renderer::new(capabilities, generation, lifetime);
        if eager {
            renderer.materialize_pipelines();
        }
        renderer
    };
    session.make_with(|| Ok(start), renderer).map_err(refused)?;
    session.devices(bindings(false)).map_err(refused)?;
    let mut told = None;
    let hosted = HostedWorld::new(session, bundle.map(<[u8]>::to_vec))?;
    Ok(hosted.with_session_record(move |session| {
        let eye = session.sim().and_then(|sim| {
            let mut eyes = sim.world().query::<&Eye>();
            let mut eyes = eyes.iter();
            eyes.next().map(|(_, eye)| *eye)
        });
        let was = std::mem::replace(&mut told, eye);
        let Some(eye) = eye.filter(|_| was != eye) else {
            return Ok(None);
        };
        // Without a binding of `PointerMotion` the window lets go of the pointer.
        if was.is_some_and(|was| was.menu != eye.menu) {
            session.rebind(bindings(eye.menu))?;
        }
        if eye.paused {
            let at = session.sim().unwrap().tick();
            let (at, player) = (Tick(at.0 + 1), Player(0));
            let kind = InputKind::Arguments(data::encode(&Args { paused: true }));
            session.input(InputEvent { at, player, kind })?;
        }
        let [x, y] = eye.turned;
        let (shots, hides, escapes) = (eye.shots, eye.hides, eye.escapes);
        let (menu, paused) = (eye.menu, eye.paused);
        let record = format!(
            r#"{{"x":{x},"y":{y},"shots":{shots},"hides":{hides},"escapes":{escapes},"menu":{menu},"paused":{paused}}}"#
        );
        // In one piece, since a window writes there at the same time.
        let _ = std::io::stderr().write_all(format!("turned {record}\n").as_bytes());
        Ok(Some(record))
    }))
}
