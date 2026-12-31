//! `exactBodyTo`: which replies replace the file, and what leaves it as it was.
use super::upload::{session, ORIGIN};
use exact_service_authority::CapSecSession;
use exact_service_http::download::{Download, StagedFile, Written};
use exact_service_http::{
    CarrierError, ExactHttpCarrier, HttpRequest, HttpResponse, HttpTransport,
};
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};

const FILES: &str = "fs.write app:/tmp";
const URL: &str = "https://api.example.test/clip";

/// What each hop answers: the status, where it redirects to and the body.
type Answer = (u16, &'static str, fn() -> Box<dyn Read>);

/// The app file `app:/tmp/clip`, which holds `old`, and a server.
struct Files {
    clip: Arc<Mutex<Vec<u8>>>,
    staged: Mutex<usize>,
    asked: Mutex<usize>,
    answers: Mutex<Vec<Answer>>,
}

struct Staged(Vec<u8>, Arc<Mutex<Vec<u8>>>);

impl StagedFile for Staged {
    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.0.extend_from_slice(bytes);
        Ok(())
    }
    fn publish(self: Box<Self>) -> Result<(), String> {
        *self.1.lock().unwrap() = self.0;
        Ok(())
    }
}

impl Files {
    fn answering(answers: &[Answer]) -> Arc<Self> {
        Arc::new(Self {
            clip: Arc::new(Mutex::new(b"old".to_vec())),
            staged: Default::default(),
            asked: Default::default(),
            answers: Mutex::new(answers.to_vec()),
        })
    }

    fn clip(&self) -> Vec<u8> {
        self.clip.lock().unwrap().clone()
    }

    fn counts(&self) -> (usize, usize) {
        (*self.staged.lock().unwrap(), *self.asked.lock().unwrap())
    }
}

impl HttpTransport for Files {
    fn resolve_ips(&self, _: &str) -> Result<Vec<IpAddr>, String> {
        Ok(vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))])
    }
    fn stage_file(&self, path: &str) -> Result<Box<dyn StagedFile>, String> {
        assert_eq!(path, "app:/tmp/clip");
        *self.staged.lock().unwrap() += 1;
        Ok(Box::new(Staged(Vec::new(), self.clip.clone())))
    }
    fn send_hop(
        &self,
        _: &HttpRequest,
        _: IpAddr,
        _: &mut dyn FnMut(usize) -> Result<(), CarrierError>,
    ) -> Result<HttpResponse<Box<dyn Read>>, CarrierError> {
        *self.asked.lock().unwrap() += 1;
        let (status, location, body) = self.answers.lock().unwrap().remove(0);
        Ok(HttpResponse {
            status,
            headers: vec![("location".into(), location.into())],
            body: body(),
        })
    }
}

fn hello() -> Box<dyn Read> {
    Box::new(&b"hello"[..])
}

/// More than the byte limit of [`fetch`].
fn large() -> Box<dyn Read> {
    Box::new(std::io::repeat(7).take(3 << 20))
}

/// A connection that ends early.
fn cut() -> Box<dyn Read> {
    struct Lost;
    impl Read for Lost {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("connection lost"))
        }
    }
    Box::new((&b"hel"[..]).chain(Lost))
}

type Fetched = Result<(HttpResponse, Option<Written>), CarrierError>;

fn fetch(session: &CapSecSession, files: &Arc<Files>) -> Fetched {
    let to = Some(Download::new("app:/tmp/clip")?);
    ExactHttpCarrier::new(session.clone(), files.clone()).fetch_to(
        "app",
        URL,
        "GET",
        vec![],
        Vec::new().into(),
        1 << 20,
        to,
    )
}

#[test]
fn only_a_whole_2xx_reply_replaces_the_file() {
    let run = |answers: &[Answer]| {
        let files = Files::answering(answers);
        let reply = fetch(&session(&[ORIGIN, FILES], None), &files);
        (reply, files.clip())
    };
    // The redirect has a body too, and it is not the file's.
    let (reply, clip) = run(&[(302, "/moved", hello), (200, "", large)]);
    let (reply, written) = reply.unwrap();
    assert_eq!((reply.status, reply.body.len()), (200, 0));
    let (path, bytes) = ("app:/tmp/clip".to_owned(), 3 << 20);
    assert_eq!(written, Some(Written { path, bytes }));
    assert!(clip == vec![7; 3 << 20], "the body arrived changed");

    for status in [199, 300, 304, 404, 503] {
        let (reply, clip) = run(&[(status, "", hello)]);
        let (reply, written) = reply.unwrap();
        assert_eq!((reply.status, &reply.body[..]), (status, &b"hello"[..]));
        assert_eq!((written, &clip[..]), (None, &b"old"[..]));
    }
    let (reply, clip) = run(&[(200, "", cut)]);
    let lost = CarrierError::Transport("connection lost".into());
    assert_eq!((reply.unwrap_err(), &clip[..]), (lost, &b"old"[..]));
}

#[test]
fn a_file_the_app_may_not_write_makes_no_request() {
    let denied = |grants: &[&str], counts| {
        let files = Files::answering(&[]);
        let Err(CarrierError::Denied(denial)) = fetch(&session(grants, None), &files) else {
            panic!("{grants:?} was enough");
        };
        assert_eq!((files.counts(), files.clip()), (counts, b"old".to_vec()));
        denial.cap
    };
    assert_eq!(denied(&[ORIGIN], (0, 0)), "fs.write");
    assert_eq!(denied(&[ORIGIN, "fs.write app:/data"], (0, 0)), "fs.write");
    assert_eq!(denied(&[ORIGIN, "fs.read app:/tmp"], (0, 0)), "fs.write");
    assert_eq!(denied(&[FILES], (1, 0)), "net.fetch");
}

#[test]
fn the_written_bytes_count_against_both_budgets() {
    use exact_grants::policy::{AppGrantPolicy, CarrierBudgetSpec};
    for (family, most, whole) in [
        ("fs.write", 5, true),
        ("fs.write", 4, false),
        ("net.fetch", 4, false),
    ] {
        let mut policy = AppGrantPolicy::empty();
        policy.app = exact_grants::GrantSet::parse(&[ORIGIN, FILES].join("\n")).unwrap();
        let mut spec = CarrierBudgetSpec::default();
        match family {
            "fs.write" => spec.max_request_bytes = Some(most),
            // The head counts too: the status and `location`.
            _ => spec.max_response_bytes = Some(most + 11),
        }
        policy.limits.insert(family.into(), spec);
        let session = CapSecSession::new(Arc::new(policy.resolve(&Default::default()).unwrap()));
        let files = Files::answering(&[(200, "", hello)]);
        let reply = fetch(&session, &files);
        if whole {
            assert_eq!((reply.is_ok(), files.clip()), (true, b"hello".to_vec()));
        } else {
            let Err(CarrierError::Denied(denial)) = reply else {
                panic!("{family} has no limit")
            };
            assert_eq!((&denial.cap[..], files.clip()), (family, b"old".to_vec()));
        }
    }
}
