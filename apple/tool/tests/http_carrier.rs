#![cfg(target_os = "macos")]
//! An app.ts `exact:http` request, sent by an action, on the iOS simulator: URLSession sends it from the app
//! worker while the main run loop keeps drawing, and an origin outside the app's grants
//! is refused before a request leaves the app.
use exact_apple_tool::{build, simulator::Simulator};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

const CONTRACT: &str = r#"component App:
  mutation granted as shape string
  mutation other as shape string
  action go:
    send granted = fetchText("granted")
    send other = fetchText("other")
  task start mount:
    after(100, go)
  view:
    column:
      text match granted { case some(t) => t, case none => "pending" }
      text match other { case some(t) => t, case none => "pending" }
"#;

#[test]
#[ignore = "builds an app.ts app and opens it on an owned iOS simulator"]
fn app_logic_fetches_a_granted_origin_through_url_session() -> exact_apple_tool::Result<()> {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in server.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).unwrap_or(0);
            let line = String::from_utf8_lossy(&buf[..n])
                .lines()
                .next()
                .unwrap_or("")
                .to_owned();
            log.lock().unwrap().push(line);
            // The reply waits, so the request is in flight while the scene draws.
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\ncontent-length: 7\r\nconnection: close\r\n\r\nfetched",
            );
        }
    });
    let app = tempfile::tempdir().unwrap();
    std::fs::write(app.path().join("app.contract"), CONTRACT).unwrap();
    std::fs::write(
        app.path().join("app.ts"),
        format!(
            "export const grants = \"net.fetch http://127.0.0.1:{port}\";\n\
             import {{ fetch }} from \"exact:http\";\n\
             export function fetchText(which: string): string {{\n\
               const host = which === \"granted\" ? \"127.0.0.1:{port}\" : \"127.0.0.2:{port}\";\n\
               try {{ return fetch(`http://${{host}}/${{which}}`); }} catch (e) {{ return \"refused\"; }}\n\
             }}\n"
        ),
    )
    .unwrap();
    let name = format!("http-carrier-{}", std::process::id());
    let product = build::build_app_core_from(
        build::Options {
            simulator: true,
            development: false,
            reference: false,
        },
        &name,
        &app.path().join("app.contract"),
    )?;
    let mut device = Simulator::fresh_named(&name)?;
    let result = (|| -> exact_apple_tool::Result<_> {
        device.install(&product)?;
        let (tree, pid) = device.launch(&product, "http.json", &["--main-stall-probe"])?;
        device.stop(pid)?;
        Ok(tree)
    })();
    device.delete()?;
    let tree = result?;
    // The server holds its reply 1.5 s; the frames keep coming while the worker waits.
    let longest = tree["mainStallMs"].as_f64().expect("stall probe reported");
    assert!(longest < 500., "main thread stalled {longest} ms: {tree}");
    let texts: Vec<_> = tree["sessions"][0]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["text"].as_str())
        .collect();
    assert!(
        texts.contains(&"fetched") && texts.contains(&"refused"),
        "{tree}"
    );
    assert_eq!(*seen.lock().unwrap(), ["GET /granted HTTP/1.1"]);
    Ok(())
}
