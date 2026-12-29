//! An Apple app that `exact dev` opened, read at its development listener.
use super::{read_answer, send_line};
use exact_diag::{ids, Applicability, Fix};
use exact_session::api::NO_LISTENER;
use exact_session_host::{About, Answer, Answered, Diagnostic, Host, Record, Revisions};
use std::{
    io::{BufReader, ErrorKind},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const BOUND: Duration = Duration::from_secs(10);

pub struct Attached {
    about: About,
    socket: Option<PathBuf>,
    at: Revisions,
}

fn refused(message: &str) -> Box<Diagnostic> {
    let fix = Fix::command(
        "Read about the app that exact dev opened",
        Applicability::None,
        ["exact", "help", "dev"],
    );
    let d = Diagnostic::new(ids::SESSION_REFUSED, message);
    Box::new(d.fix(fix))
}

impl Attached {
    pub fn new(socket: Option<&Path>) -> Self {
        Self::apple("ios", socket)
    }

    pub fn macos(socket: Option<&Path>) -> Self {
        Self::apple("macos", socket)
    }

    fn apple(name: &str, socket: Option<&Path>) -> Self {
        Self {
            about: About {
                host: name.into(),
                design: String::new(),
                platform: Some(name.into()),
                refuses: vec![],
            },
            socket: socket.map(Path::to_path_buf),
            at: Revisions::default(),
        }
    }

    /// The listener opens its socket after the first screen, so a missing one can still come.
    fn connect(&self) -> Result<UnixStream, Box<Diagnostic>> {
        let socket = self.socket.as_deref().ok_or_else(|| {
            refused(&format!("No command can read the app that `exact dev {}` opened, or act in it. {NO_LISTENER}", self.about.host))
        })?;
        let until = Instant::now() + BOUND;
        loop {
            match UnixStream::connect(socket) {
                Ok(stream) => return Ok(stream),
                // AppKit binds the socket before it starts accepting connections.
                Err(e)
                    if Instant::now() < until
                        && (e.kind() == ErrorKind::NotFound
                            || (self.about.host == "macos"
                                && self.at.applied == 0
                                && e.kind() == ErrorKind::ConnectionRefused)) =>
                {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(error) => {
                    if self.about.host == "macos" {
                        return Err(refused(&format!("The Mac app is not running ({error}). Press m in the development terminal to reopen it.")));
                    }
                    return Err(refused(
                        "The app that `exact dev ios` opened is not running. Press i in that terminal to open it again.",
                    ));
                }
            }
        }
    }

    /// A record takes a connection of its own, so that a save can reach the app between two.
    fn exchange(&mut self, record: &Record) -> Result<Answered, Box<Diagnostic>> {
        let wire = serde_json::to_value(record).map_err(|e| refused(&e.to_string()))?;
        let stream = self.connect()?;
        let line = (stream.set_read_timeout(Some(BOUND)))
            .and_then(|()| stream.set_write_timeout(Some(BOUND)))
            .and_then(|()| send_line(&mut BufReader::new(stream), &wire));
        let line = line.map_err(|_| {
            if self.about.host == "macos" {
                return refused("The Mac app did not answer. Read the screen before you repeat an input.");
            }
            refused("The app that `exact dev ios` opened did not answer. Bring it to the front of the Simulator. Read the screen before you repeat an input.")
        })?;
        let value: serde_json::Value =
            serde_json::from_slice(&line).map_err(|e| refused(&e.to_string()))?;
        if self.about.host == "macos" {
            if let Some(why) = value["error"].as_str() {
                return Err(refused(why));
            }
        }
        read_answer(&mut self.at, &wire, value)
    }
}

impl Host for Attached {
    fn about(&self) -> &About {
        &self.about
    }

    fn send(&mut self, record: Record) -> Answer {
        // The app belongs to the person, so closing this host leaves it open.
        let result = match record {
            Record::Close => Ok(Answered::Closed),
            record => self.exchange(&record),
        };
        Answer {
            at: self.at,
            result,
        }
    }
}
