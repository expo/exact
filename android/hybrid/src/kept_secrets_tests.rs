use super::{Cipher, KeptFiles, LEASE};
use std::fs::{self, OpenOptions};
use std::time::Duration;

/// Seals by prefixing the name and flipping bits, so a sealed file opens only as its name and
/// holds no plain text.
struct Fake;

impl Cipher for Fake {
    fn seal(&self, name: &str, value: &[u8]) -> Result<Vec<u8>, String> {
        let mut sealed = name.as_bytes().to_vec();
        sealed.push(0);
        sealed.extend(value.iter().map(|b| b ^ 0xa5));
        Ok(sealed)
    }

    fn open(&self, name: &str, sealed: &[u8]) -> Result<Option<Vec<u8>>, String> {
        if sealed == b"lost key" {
            return Ok(None);
        }
        let rest = sealed
            .strip_prefix(name.as_bytes())
            .and_then(|rest| rest.strip_prefix(&[0]))
            .ok_or("secret EIO: keystore open: tag mismatch")?;
        Ok(Some(rest.iter().map(|b| b ^ 0xa5).collect()))
    }
}

fn store() -> (tempfile::TempDir, KeptFiles<Fake>) {
    let dir = tempfile::tempdir().unwrap();
    let files = KeptFiles::new(Fake, dir.path().join("exact.secrets"));
    (dir, files)
}

#[test]
fn a_name_never_kept_reads_absent_and_a_kept_one_reads_back() {
    let (_dir, files) = store();
    assert_eq!(files.read("totp.entries"), Ok(None));
    assert_eq!(files.write("totp.entries", None, Some("[1,2]")), Ok(true));
    assert_eq!(
        files.read("totp.entries").unwrap().as_deref(),
        Some("[1,2]")
    );
    assert_eq!(files.write("totp.entries", None, Some("[3]")), Ok(true));
    assert_eq!(files.read("totp.entries").unwrap().as_deref(), Some("[3]"));
}

#[test]
fn a_removal_forgets_the_value_and_an_absent_one_succeeds() {
    let (_dir, files) = store();
    assert_eq!(files.write("token", None, None), Ok(true));
    files.write("token", None, Some("abc")).unwrap();
    assert_eq!(files.write("token", None, None), Ok(true));
    assert_eq!(files.read("token"), Ok(None));
}

#[test]
fn a_write_that_names_what_it_saw_changes_nothing_after_another_writer() {
    let (_dir, files) = store();
    files.write("token", None, Some("theirs")).unwrap();
    assert_eq!(files.write("token", Some(None), Some("mine")), Ok(false));
    assert_eq!(files.write("token", Some(Some("old")), None), Ok(false));
    assert_eq!(files.read("token").unwrap().as_deref(), Some("theirs"));
    assert_eq!(
        files.write("token", Some(Some("theirs")), Some("mine")),
        Ok(true)
    );
    assert_eq!(files.read("token").unwrap().as_deref(), Some("mine"));
}

#[test]
fn the_file_holds_no_plain_value_and_opens_only_as_its_own_name() {
    let (_dir, files) = store();
    files.write("a", None, Some("hunter2-value")).unwrap();
    let sealed = fs::read(files.path("a").unwrap()).unwrap();
    assert!(!sealed.windows(6).any(|w| w == b"hunter"));
    fs::copy(files.path("a").unwrap(), files.path("b").unwrap()).unwrap();
    let refused = files.read("b").unwrap_err();
    assert!(refused.starts_with("secret EIO"), "{refused}");
    assert!(!refused.contains("hunter"));
}

#[test]
fn names_outside_the_grammar_reach_no_file() {
    let (dir, files) = store();
    for name in ["", "..", "a/b", "Upper", &"x".repeat(65)] {
        let refused = files.write(name, None, Some("v")).unwrap_err();
        assert!(refused.starts_with("secret EINVAL"), "{name}: {refused}");
        assert!(files.read(name).unwrap_err().starts_with("secret EINVAL"));
    }
    assert!(!dir.path().join("exact.secrets").exists());
}

#[test]
fn a_held_lease_makes_a_write_wait_and_then_refuse() {
    let (_dir, mut files) = store();
    files.wait = Duration::from_millis(50);
    files.write("token", None, Some("first")).unwrap();
    let other = OpenOptions::new()
        .write(true)
        .open(files.directory.join(LEASE))
        .unwrap();
    other.lock().unwrap();
    let refused = files.write("token", None, Some("second")).unwrap_err();
    assert!(refused.starts_with("secret EBUSY"), "{refused}");
    assert_eq!(files.read("token").unwrap().as_deref(), Some("first"));
    other.unlock().unwrap();
    assert_eq!(files.write("token", None, Some("second")), Ok(true));
}

#[test]
fn a_replace_leaves_no_staged_file() {
    let (_dir, files) = store();
    files.write("token", None, Some("one")).unwrap();
    files.write("token", None, Some("two")).unwrap();
    let mut names: Vec<_> = fs::read_dir(&files.directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, [".lease", "k-token"]);
}

#[test]
fn losing_the_key_makes_the_value_absent_until_the_next_write() {
    let (_dir, files) = store();
    files.write("entry", None, Some("old")).unwrap();
    fs::write(files.path("entry").unwrap(), b"lost key").unwrap();
    assert_eq!(files.read("entry"), Ok(None));
    assert_eq!(
        files.write("entry", Some(Some("old")), Some("stale")),
        Ok(false)
    );
    assert_eq!(files.write("entry", Some(None), Some("")), Ok(true));
    assert_eq!(files.read("entry"), Ok(Some(String::new())));
}

#[test]
fn queries_read_each_time_and_keep_only_live_answers() {
    use exact_data_seam::{Answer, DataError, DataSource, Store, Value};
    use exact_engine_api::Reply;
    use exact_engine_carrier::{Adapter, While};
    const GRANTS: &str = "secret.keep token";
    struct Counter;
    impl DataSource for Counter {
        fn grants(&self) -> &str {
            GRANTS
        }
        fn query(&mut self, name: &str, _: &[Value]) -> Result<Value, DataError> {
            Err(DataError::UnknownSource(name.into()))
        }
        fn answer(
            &mut self,
            store: &mut Store,
            name: &str,
            _: &[Value],
        ) -> Result<Answer, DataError> {
            let count = store.get("token").unwrap_or("0").parse::<u32>().unwrap() + 1;
            store.set("token", &count.to_string())?;
            match name {
                "fail" => return self.query(name, &[]).map(Answer::Now),
                "outside" => {
                    store.get("other");
                }
                _ => {}
            }
            Ok(Value::Number(count.into()).into())
        }
    }
    let (dir, _) = store();
    let session = || {
        let mut source = Adapter(Counter);
        let mut host = super::live::Queries {
            grants: GRANTS,
            files: Ok(KeptFiles::new(Fake, dir.path().join("exact.secrets"))),
        };
        move |name: &str| {
            let checks = std::cell::Cell::new(0);
            let waits = || {
                checks.set(checks.get() + 1);
                name != "cancel" || checks.get() <= 2
            };
            let Reply::Called(result) = source.answer_with(
                name,
                &Value::list(vec![]).to_bytes(),
                &mut While(&mut host, &waits),
            ) else {
                panic!()
            };
            result.map(|bytes| Value::from_bytes(&bytes).unwrap())
        }
    };
    let mut first = session();
    assert_eq!(first("count").unwrap(), Value::Number(1.));
    let mut second = session();
    assert_eq!(second("count").unwrap(), Value::Number(2.));
    assert!(first("fail").is_err());
    assert!(first("outside")
        .unwrap_err()
        .message
        .contains("secret other is not granted"));
    assert!(first("cancel").is_err());
    assert_eq!(first("count").unwrap(), Value::Number(3.));
}
