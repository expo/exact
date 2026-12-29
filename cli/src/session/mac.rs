//! One AppKit development process per Studio copy (LLP 1172.025 A2a).
use exact_session_host::{
    About, Answer, Answered, Applied, Diagnostic, Host, Record, Revisions, Through, Verdict,
};
use serde_json::{json, Value};
use std::{
    io::{BufReader, Write},
    os::unix::{fs::PermissionsExt, net::UnixStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

pub(super) fn launch(app: &Path, dir: &Path) -> Result<exact_session_host::Copy, String> {
    Ok(Box::new(Mac::start(app, dir)?))
}

struct Mac {
    about: About,
    app: PathBuf,
    dir: PathBuf,
    _bundle: tempfile::TempDir,
    socket: tempfile::TempDir,
    child: Child,
    at: Revisions,
    inputs: Vec<Record>,
}

impl Mac {
    fn start(app: &Path, dir: &Path) -> Result<Self, String> {
        let about = About {
            host: "macos".into(),
            platform: Some("macos".into()),
            design: exact_session_host::revision(app)?,
            refuses: vec![],
        };
        // Use the development host's shared compiler cache. Each generation
        // keeps its own bundle so replay cannot replace a running app's resources.
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let bundle = tempfile::tempdir_in(dir).map_err(|e| e.to_string())?;
        let output = bundle.path().join(".exact/dev-macos");
        let product = exact_macos::build::build_or_stamp_dev_host(app, &output)?;
        // The board directory can exceed sockaddr_un.sun_path.
        let socket = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir_in("/tmp")
            .map_err(|e| e.to_string())?;
        let child = Command::new(product.executable)
            .arg("--exact-control-socket")
            .arg(socket.path().join("control"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut mac = Self {
            about,
            app: app.into(),
            dir: dir.into(),
            _bundle: bundle,
            socket,
            child,
            at: Revisions::default(),
            inputs: vec![],
        };
        mac.call(json!({"op":"ping"}))?;
        Ok(mac)
    }

    fn call(&mut self, command: Value) -> Result<Value, String> {
        let path = self.socket.path().join("control");
        let until = Instant::now() + Duration::from_secs(30);
        let mut stream = loop {
            if let Some(status) = self.child.try_wait().map_err(|e| e.to_string())? {
                return Err(format!("Mac app exited with {status}"));
            }
            match UnixStream::connect(&path) {
                Ok(stream) => break stream,
                Err(_) if command["op"] == "ping" && Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(format!("Cannot reach the Mac window: {e}")),
            }
        };
        let timeout = Some(Duration::from_secs(10));
        let mut line = vec![];
        stream
            .set_write_timeout(timeout)
            .and_then(|_| stream.set_read_timeout(timeout))
            .and_then(|_| writeln!(stream, "{command}"))
            .and_then(|_| exact_session_host::read_reply(&mut BufReader::new(stream), &mut line))
            .map_err(|e| e.to_string())?;
        let reply: Value = serde_json::from_slice(&line).map_err(|e| e.to_string())?;
        if reply["ok"] != true {
            return Err(reply["error"]
                .as_str()
                .unwrap_or("Mac app refused the input")
                .into());
        }
        if let Some(revision) = reply["revision"].as_u64() {
            self.at.applied = revision;
        }
        Ok(reply)
    }

    fn stop(&mut self) {
        if self.call(json!({"op":"close"})).is_ok() {
            let until = Instant::now() + Duration::from_secs(3);
            while Instant::now() < until {
                if let Ok(Some(_)) = self.child.try_wait() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn apply(&mut self, record: Record) -> Result<Answered, String> {
        let command = match &record {
            Record::Open(url) => json!({"op":"open","url":url}),
            Record::Press(id) => json!({"op":"press","testId":id}),
            Record::Type { test_id, text } => json!({"op":"type","testId":test_id,"text":text}),
            Record::Back => json!({"op":"back"}),
            Record::Url => {
                let reply = self.call(json!({"op":"show"}))?;
                return Ok(Answered::Url(url(&reply)?));
            }
            Record::SetToken { .. } => {
                // Studio has written the candidate design. Keep the old window until
                // the new one has accepted the whole input sequence.
                let mut next = Self::start(&self.app, &self.dir)?;
                for input in &self.inputs {
                    next.apply(input.clone())?;
                }
                *self = next;
                return Ok(Answered::TokenSet(Applied::Replayed));
            }
            Record::Close => {
                self.stop();
                return Ok(Answered::Closed);
            }
            _ => return Err("The Mac window cannot perform this Studio operation".into()),
        };
        let reply = self.call(command)?;
        let answer = if matches!(record, Record::Open(_)) {
            Answered::Opened(Ok(url(&reply)?))
        } else {
            Answered::Input {
                verdict: Verdict::Accepted,
                through: Through::Platform,
            }
        };
        self.inputs.push(record);
        Ok(answer)
    }
}

fn url(reply: &Value) -> Result<String, String> {
    reply["url"]
        .as_str()
        .map(String::from)
        .ok_or_else(|| "Mac app returned no URL".into())
}

impl Host for Mac {
    fn about(&self) -> &About {
        &self.about
    }

    fn send(&mut self, record: Record) -> Answer {
        let result = self
            .apply(record)
            .map_err(|why| Box::new(Diagnostic::new(exact_diag::ids::SESSION_REFUSED, why)));
        Answer {
            at: self.at,
            result,
        }
    }
}

impl Drop for Mac {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            self.stop();
        }
    }
}
