//! The displays of an X server, by its RandR extension.
use super::Output;
use std::os::fd::{AsFd, BorrowedFd};
use x11rb::{
    connection::Connection,
    errors::ReplyError,
    protocol::randr::{ConnectionExt, NotifyMask, Rotation},
    rust_connection::RustConnection,
};

pub(super) struct Server {
    pub(super) connection: RustConnection,
    pub(super) root: u32,
}

/// Quarter turns of the picture counterclockwise. A mirrored picture keeps its turn.
fn quarters(rotation: Rotation) -> u32 {
    let turns = [Rotation::ROTATE90, Rotation::ROTATE180, Rotation::ROTATE270];
    let turn = turns.iter().position(|turn| rotation.contains(*turn));
    turn.map_or(0, |i| i as u32 + 1)
}

impl Server {
    pub fn open(name: &str) -> Option<Self> {
        let (connection, screen) = RustConnection::connect(Some(name)).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        // The server sends no event of version 1.2 to a client that did not name a version.
        connection.randr_query_version(1, 3).ok()?.reply().ok()?;
        let changes = NotifyMask::CRTC_CHANGE;
        let selected = connection.randr_select_input(root, changes).ok()?;
        selected.check().ok()?;
        Some(Self { connection, root })
    }

    pub fn fd(&self) -> BorrowedFd<'_> {
        self.connection.stream().as_fd()
    }

    pub fn outputs(&self) -> Option<Vec<Output>> {
        loop {
            while self.connection.poll_for_event().ok()?.is_some() {}
            let outputs = self.read().ok()?;
            // An event that arrived among the replies is no longer on the socket.
            if self.connection.poll_for_event().ok()?.is_none() {
                return Some(outputs);
            }
        }
    }

    fn read(&self) -> Result<Vec<Output>, ReplyError> {
        let server = &self.connection;
        let all = server.randr_get_screen_resources_current(self.root)?;
        let all = all.reply()?;
        let mut outputs = Vec::new();
        for id in all.crtcs {
            let lit = server.randr_get_crtc_info(id, all.config_timestamp)?;
            let lit = lit.reply()?;
            for output in lit.outputs {
                let info = server.randr_get_output_info(output, all.config_timestamp)?;
                let name = String::from_utf8_lossy(&info.reply()?.name).into_owned();
                let size = (lit.width.into(), lit.height.into());
                outputs.push(Output::new(name, quarters(lit.rotation), size));
            }
        }
        Ok(outputs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_rotation_has_its_turn() {
        let turned = [
            Rotation::ROTATE0,
            Rotation::ROTATE90,
            Rotation::ROTATE180,
            Rotation::ROTATE270,
        ];
        assert_eq!(turned.map(quarters), [0, 1, 2, 3]);
        let mirrored = turned.map(|turn| quarters(turn | Rotation::REFLECT_X));
        assert_eq!(mirrored, [0, 1, 2, 3]);
    }
}
