#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

use exact_plan::{Plan, Value};
use exact_windows::{Answer, Calls, Script, Sources};
use std::path::Path;

#[cfg(test)]
#[path = "../tests/sheet/app.rs"]
mod tests;

fn plan() -> Result<Plan, String> {
    Plan::decode(include_bytes!(concat!(env!("OUT_DIR"), "/sheet.plan")))
        .map_err(|e| format!("Cannot load Sheet: {e:?}"))
}

struct Table {
    text: String,
    script: Script,
}

impl Table {
    fn new(plan: &Plan, text: String) -> Result<Self, String> {
        let code = include_bytes!(concat!(env!("OUT_DIR"), "/sheet.ibc"));
        let script = Script::verified(plan, code.to_vec(), &["tableText".into()])?;
        Ok(Self { text, script })
    }
}

impl Sources for Table {
    const NAMES: &'static [&'static str] = &["tableText", "calculate"];
    const MANIFEST: Option<&'static str> = Some(include_str!("../../../apps/sheet/app.json"));
}

impl Calls for Table {
    fn call(&mut self, name: &str, args: &[Value], answer: Answer) {
        match name {
            "tableText" if args.is_empty() => answer.give(Ok(Value::str(&self.text))),
            "calculate" => self.script.call(name, args, answer),
            _ => answer.give(Err("Unknown table request.".into())),
        }
    }
}

fn read(path: &Path) -> Result<String, String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("tsv"))
    {
        return Err("Choose a tab-separated .tsv file.".into());
    }
    let bytes = exact_windows::snapshot(path, 64 * 1024, "Open a table of at most 64 KiB.")?;
    String::from_utf8(bytes).map_err(|_| "Save the table as UTF-8.".into())
}

#[cfg(windows)]
fn launch() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let text = match args.next() {
        None => include_str!("../../../apps/sheet/Market.tsv").to_owned(),
        Some(path) if args.len() == 0 => read(Path::new(&path))?,
        Some(_) => return Err("Open one table at a time.".into()),
    };
    let plan = plan()?;
    let calls = Table::new(&plan, text)?;
    exact_windows::run_with_calls(plan, calls)
}

#[cfg(windows)]
fn main() -> Result<(), String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
    launch().inspect_err(|error| unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(error.as_str()),
            w!("Sheet"),
            MB_ICONERROR,
        );
    })
}

#[cfg(not(windows))]
fn main() -> Result<(), String> {
    Err("Run Sheet on Windows.".into())
}
