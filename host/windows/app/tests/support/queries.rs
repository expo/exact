use super::*;
use std::fs;

#[test]
#[ignore = "builds the reader with exact.exe and uses UI Automation on a private desktop"]
fn reader_answers_next_and_wakes_from_its_thread() -> Result<()> {
    unsafe fn check(desktop: &HSTRING, program: &Path) -> Result<()> {
        let window = Window::open(desktop, program)?;
        window.shows("article 1 call 1");
        window.press("Next")?;
        window.shows("article 2 call 2");
        fs::write(program.with_file_name("wake"), []).unwrap();
        window.shows("article 2 call 3");
        window.close()
    }
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .unwrap();
    let id = format!("test.exact.reader{}", std::process::id());
    let manifest = serde_json::json!({
        "app":{"id":id,"name":"Reader"},
        "rust":{"module":{"package":"reader-logic"}}
    });
    fs::write(root.join("app.json"), manifest.to_string()).unwrap();
    fs::write(
        root.join("app.contract"),
        r#"component App:
  state page = 1
  action next:
    page = page + 1
  resource title = article(page) as shape string
  view:
    column:
      text title
      button "Next" press=next
"#,
    )
    .unwrap();
    for (name, dependency, path, more) in [
        ("data", "exact-data-seam", "data/seam", ""),
        (
            "logic",
            "exact-logic-abi",
            "logic/abi",
            "reader-data={path='../data'}\n[lib]\ncrate-type=['cdylib']",
        ),
    ] {
        fs::create_dir_all(root.join(name).join("src")).unwrap();
        let cargo = format!("[package]\nname='reader-{name}'\nversion='0.1.0'\nedition='2021'\n[dependencies]\n{dependency}={{path={:?}}}\n{more}", sdk.join(path));
        fs::write(root.join(name).join("Cargo.toml"), cargo).unwrap();
    }
    fs::write(
        root.join("logic/src/lib.rs"),
        "exact_logic_abi::export!(reader_data::Reader,reader_data::Reader::default());",
    )
    .unwrap();
    fs::write(
        root.join("data/src/lib.rs"),
        r#"
use exact_data_seam::{DataError, DataSource, Native, Value};
#[derive(Default)]
pub struct Reader(Native, usize);
impl DataSource for Reader {
    fn native(&self) -> Option<Native> { Some(self.0.clone()) }
    fn query(&mut self, source: &str, args: &[Value]) -> Result<Value, DataError> {
        assert_eq!(source, "article");
        self.1 += 1;
        if self.1 == 2 {
            let wake = self.0.waker();
            std::thread::spawn(move || {
                let signal = std::env::current_exe().unwrap().with_file_name("wake");
                while !signal.exists() {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                wake.wake();
            });
        }
        Ok(Value::str(&format!("article {} call {}", args[0].as_number().unwrap(), self.1)))
    }
}
"#,
    )
    .unwrap();
    let (built, said) = exact(root, "build windows");
    assert!(built, "{said}");
    operated(
        &root.join("target/exact-windows/build/Reader/Reader.exe"),
        &id,
        check,
    )
}
