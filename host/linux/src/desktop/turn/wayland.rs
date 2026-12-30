//! The displays of a Wayland compositor, by its `wl_output` globals.
use super::Output;
use std::os::fd::{AsFd, BorrowedFd};
use wayland_client::{
    protocol::{
        wl_output::{self, Mode, WlOutput},
        wl_registry::{self, WlRegistry},
    },
    Connection, Dispatch, EventQueue, QueueHandle, WEnum,
};

pub(super) struct Server {
    queue: EventQueue<Outputs>,
    outputs: Outputs,
}

#[derive(Default)]
struct Outputs(Vec<Entry>);

struct Entry {
    global: u32,
    proxy: WlOutput,
    /// What the compositor has said since the last `done`, which makes it valid at once.
    next: State,
    shown: Option<Output>,
}

#[derive(Clone, Default)]
struct State {
    name: String,
    transform: u32,
    /// The size before the turn.
    size: (i32, i32),
}

impl State {
    fn output(&self) -> Output {
        let (width, height) = self.size;
        // The transforms from 4 on are the same turns of a mirrored picture.
        let size = match self.transform % 2 {
            0 => (width, height),
            _ => (height, width),
        };
        Output::new(self.name.clone(), self.transform, size)
    }
}

impl Server {
    pub fn open() -> Option<Self> {
        let connection = Connection::connect_to_env().ok()?;
        let mut queue = connection.new_event_queue();
        connection.display().get_registry(&queue.handle(), ());
        let mut outputs = Outputs::default();
        // The first round names the displays and the second describes them.
        queue.roundtrip(&mut outputs).ok()?;
        queue.roundtrip(&mut outputs).ok()?;
        Some(Self { queue, outputs })
    }

    pub fn fd(&self) -> BorrowedFd<'_> {
        self.queue.as_fd()
    }

    pub fn outputs(&mut self) -> Option<Vec<Output>> {
        self.queue.dispatch_pending(&mut self.outputs).ok()?;
        if let Some(events) = self.queue.prepare_read() {
            match events.read() {
                Err(wayland_client::backend::WaylandError::Io(e))
                    if e.kind() == std::io::ErrorKind::WouldBlock => {}
                read => {
                    read.ok()?;
                }
            }
        }
        self.queue.dispatch_pending(&mut self.outputs).ok()?;
        self.queue.flush().ok()?;
        let shown = self.outputs.0.iter().filter_map(|o| o.shown.clone());
        Some(shown.collect())
    }
}

impl Dispatch<WlRegistry, ()> for Outputs {
    fn event(
        outputs: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name: global,
                interface,
                version,
            } if interface == "wl_output" => outputs.0.push(Entry {
                global,
                // Version 4 names the connector.
                proxy: registry.bind(global, version.min(4), queue, ()),
                next: State::default(),
                shown: None,
            }),
            wl_registry::Event::GlobalRemove { name } => {
                outputs.0.retain(|output| output.global != name);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlOutput, ()> for Outputs {
    fn event(
        outputs: &mut Self,
        proxy: &WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = outputs.0.iter_mut().find(|o| o.proxy == *proxy) else {
            return;
        };
        match event {
            wl_output::Event::Geometry { transform, .. } => {
                output.next.transform = transform.into();
            }
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(Mode::Current) => output.next.size = (width, height),
            wl_output::Event::Name { name } => output.next.name = name,
            wl_output::Event::Done => output.shown = Some(output.next.output()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_plan::orientation::{screen_angle, screen_type};
    use wl_output::Transform::*;

    #[test]
    fn each_transform_has_its_position() {
        let read = |transform: wl_output::Transform, size| {
            let output = State {
                transform: transform.into(),
                size,
                ..State::default()
            };
            let screen = output.output().screen;
            (screen_type(screen), screen_angle(screen))
        };
        let turns = [
            [Normal, Flipped],
            [_90, Flipped90],
            [_180, Flipped180],
            [_270, Flipped270],
        ];
        let wide = [
            ("landscape-primary", 0),
            ("portrait-secondary", 270),
            ("landscape-secondary", 180),
            ("portrait-primary", 90),
        ];
        let tall = [
            ("portrait-primary", 0),
            ("landscape-secondary", 270),
            ("portrait-secondary", 180),
            ("landscape-primary", 90),
        ];
        for (i, turn) in turns.into_iter().enumerate() {
            for transform in turn {
                assert_eq!(read(transform, (1920, 1080)), wide[i], "{transform:?}");
                assert_eq!(read(transform, (1080, 1920)), tall[i], "{transform:?}");
            }
        }
    }
}
