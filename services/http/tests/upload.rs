//! `exactBodyFrom`: the checks before the first request and the bytes each hop sends.
use exact_grants::AppFilePart;
use exact_service_authority::CapSecSession;
use exact_service_http::upload::{self, Progress, RequestBody, Upload};
use exact_service_http::{
    CarrierError, ExactHttpCarrier, HttpRequest, HttpResponse, HttpTransport,
};
use std::net::{IpAddr, Ipv4Addr};
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub(super) const ORIGIN: &str = "net.fetch https://api.example.test";
const FILES: &str = "fs.read app:/tmp";
const URL: &str = "https://api.example.test/part";

/// One app file on disk, and a server that answers each hop from a script.
struct Files {
    dir: PathBuf,
    opened: Mutex<Vec<String>>,
    resolved: Mutex<usize>,
    sent: Mutex<Vec<(String, Vec<u8>)>>,
    /// What a caller would read as each hop starts.
    progress: Mutex<Vec<Option<(u64, u64)>>>,
    upload: Mutex<Option<Arc<Progress>>>,
    script: Mutex<Vec<(u16, &'static str)>>,
}

/// 0, 1, 2, ... so that every position tells which byte it is.
fn bytes(range: std::ops::Range<usize>) -> Vec<u8> {
    range.map(|i| (i % 251) as u8).collect()
}

impl Files {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("exact-upload-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("clip"), bytes(0..1000)).unwrap();
        Self {
            dir,
            opened: Default::default(),
            resolved: Default::default(),
            sent: Default::default(),
            progress: Default::default(),
            upload: Default::default(),
            script: Default::default(),
        }
    }

    fn answering(self, script: &[(u16, &'static str)]) -> Self {
        *self.script.lock().unwrap() = script.to_vec();
        self
    }

    fn sent(&self) -> Vec<(String, Vec<u8>)> {
        std::mem::take(&mut self.sent.lock().unwrap())
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl HttpTransport for Files {
    fn resolve_ips(&self, _: &str) -> Result<Vec<IpAddr>, String> {
        *self.resolved.lock().unwrap() += 1;
        // The app replaces the file between the call and the first byte.
        let next = self.dir.join("next");
        std::fs::write(&next, vec![255; 1000]).unwrap();
        std::fs::rename(next, self.dir.join("clip")).unwrap();
        Ok(vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))])
    }

    fn open_file(&self, path: &str) -> Result<upload::AppFile, String> {
        self.opened.lock().unwrap().push(path.to_owned());
        let file = std::fs::File::open(self.dir.join("clip")).map_err(|e| e.to_string())?;
        upload::whole(file)
    }

    fn send_hop(
        &self,
        req: &HttpRequest,
        _: IpAddr,
        _: &mut dyn FnMut(usize) -> Result<(), CarrierError>,
    ) -> Result<HttpResponse<Box<dyn std::io::Read>>, CarrierError> {
        if let Some(upload) = &*self.upload.lock().unwrap() {
            self.progress.lock().unwrap().push(upload.read());
        }
        let mut body = req.body.clone();
        if let Some(part) = &req.file {
            assert!(body.is_empty());
            body.resize(part.len as usize, 0);
            part.file.read_exact_at(&mut body, part.start).unwrap();
            part.progress.record(part.len);
        }
        let sent = (format!("{} {}", req.method.as_str(), req.url), body);
        self.sent.lock().unwrap().push(sent);
        let mut script = self.script.lock().unwrap();
        let (status, location) = match script.len() {
            0 => (200, ""),
            _ => script.remove(0),
        };
        Ok(HttpResponse {
            status,
            headers: vec![("location".into(), location.into())],
            body: Box::new(std::io::Cursor::new(b"hello".to_vec())),
        })
    }
}

pub(super) fn session(grants: &[&str], max_request_bytes: Option<u64>) -> CapSecSession {
    use exact_grants::policy::{AppGrantPolicy, CarrierBudgetSpec};
    let mut policy = AppGrantPolicy::empty();
    policy.app = exact_grants::GrantSet::parse(&grants.join("\n")).unwrap();
    policy.limits.insert(
        "net.fetch".into(),
        CarrierBudgetSpec {
            max_request_bytes,
            ..Default::default()
        },
    );
    CapSecSession::new(Arc::new(policy.resolve(&Default::default()).unwrap()))
}

fn send(
    session: CapSecSession,
    files: &Arc<Files>,
    url: &str,
    (start, end): (u64, Option<u64>),
) -> Result<u16, CarrierError> {
    let path = "app:/tmp/clip".into();
    let part = Upload::new(AppFilePart { path, start, end })?;
    *files.upload.lock().unwrap() = Some(part.progress.clone());
    ExactHttpCarrier::new(session, files.clone())
        .fetch("app", url, "PUT", vec![], RequestBody::File(part), 1 << 20)
        .map(|reply| reply.status)
}

#[test]
fn a_part_that_may_not_go_out_makes_no_request() {
    let files = Arc::new(Files::new("refused"));
    let whole = (0, None);
    let denied =
        |grants: &[&str], url| match send(session(grants, None), &files, url, whole).unwrap_err() {
            CarrierError::Denied(denial) => denial.cap,
            other => panic!("{other:?}"),
        };
    // Without the file's grant the host is not even asked for it.
    assert!(denied(&[ORIGIN], URL).starts_with("fs.read"));
    assert!(denied(&[ORIGIN, "fs.read app:/data"], URL).starts_with("fs.read"));
    assert!(files.opened.lock().unwrap().is_empty());
    assert!(denied(&[ORIGIN, FILES], "https://other.example.test/").starts_with("net.fetch"));

    let both = || session(&[ORIGIN, FILES], None);
    for range in [(0, Some(1001)), (1001, None)] {
        let Err(CarrierError::Transport(why)) = send(both(), &files, URL, range) else {
            panic!("a range past the end went out");
        };
        assert!(why.contains("1000 bytes") && why.contains("1001"), "{why}");
    }
    let Err(CarrierError::InvalidInput(why)) = send(both(), &files, URL, (9, Some(8))) else {
        panic!("a range that ends before it starts went out");
    };
    assert!(why.contains("start 9 is after end 8"), "{why}");
    assert_eq!(*files.resolved.lock().unwrap(), 0);
    assert!(files.sent().is_empty());
}

/// The transport replaces the file under its name before every hop. The bytes are still those
/// of the file the call opened, on each hop from the first byte of the part.
#[test]
fn every_hop_sends_the_part_of_the_opened_file() {
    let part = bytes(100..350);
    let hop = |method: &str, path: &str, body: &[u8]| {
        (
            format!("{method} https://api.example.test{path}"),
            body.to_vec(),
        )
    };
    let run = |name, script: &[(u16, &'static str)], range| {
        let files = Arc::new(Files::new(name).answering(script));
        let status = send(session(&[ORIGIN, FILES], None), &files, URL, range).unwrap();
        let started = files.progress.lock().unwrap().clone();
        (status, files.sent(), started)
    };
    let inner = (100, Some(350));
    assert_eq!(
        run("kept", &[(307, "/a"), (308, "/b"), (503, "")], inner),
        (
            503,
            vec![
                hop("PUT", "/part", &part),
                hop("PUT", "/a", &part),
                hop("PUT", "/b", &part)
            ],
            vec![Some((0, 250)); 3]
        )
    );
    // A redirect that changes the method drops the body.
    let (_, sent, started) = run("dropped", &[(303, "/seen")], inner);
    assert_eq!(sent, [hop("PUT", "/part", &part), hop("GET", "/seen", &[])]);
    assert_eq!(started, [Some((0, 250)), None]);
    assert_eq!(
        run("open-end", &[], (990, None)).1,
        [hop("PUT", "/part", &bytes(990..1000))]
    );
    assert_eq!(
        run("empty", &[], (1000, None)).1,
        [hop("PUT", "/part", &[])]
    );
}

#[test]
fn a_part_counts_against_the_request_budget_but_not_the_byte_limit() {
    let files = Arc::new(Files::new("budget"));
    let session = session(&[ORIGIN, FILES], Some(700));
    let part = Upload::new(AppFilePart::whole("app:/tmp/clip")).unwrap();
    let body = RequestBody::File(part);
    let refused = ExactHttpCarrier::new(session.clone(), files.clone())
        .fetch("app", URL, "PUT", vec![], body, 10)
        .unwrap_err();
    assert!(matches!(refused, CarrierError::Denied(_)), "{refused:?}");
    assert_eq!(send(session, &files, URL, (0, Some(700))), Ok(200));
}
