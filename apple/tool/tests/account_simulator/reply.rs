use super::*;
use std::io::{Read, Write};

#[test]
#[ignore = "signs in on an iOS simulator and holds an HTTP reply open until sign-out"]
fn sign_out_closes_the_chat_reply() {
    let idp = provider(0, "acct-a");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let guide = std::fs::read_to_string(root().join("docs/site/pages/typescript.md")).unwrap();
    let section = guide
        .split_once("### Read a reply as it arrives")
        .unwrap()
        .1;
    let block = |kind| {
        section
            .split_once(kind)
            .unwrap()
            .1
            .split_once("\n```")
            .unwrap()
            .0
    };
    let script = block("```ts\n").replace("https://api.example.test", &origin);
    let resource = block("```contract\n");
    let app = notebook_at(port(&idp), |source| {
        source
            .replace(
                "  action signIn:",
                &format!("  state question = \"hello\"\n  {resource}\n  action signIn:"),
            )
            .replace(
                "    column gap=8:",
                "    column gap=8:\n      text `Reply ${reply}`",
            )
    });
    let path = app.path().join("app.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    manifest["dataActor"] = serde_json::json!({"scope":"session-reset","sources":["answer"]});
    std::fs::write(path, manifest.to_string()).unwrap();
    std::fs::write(app.path().join("app.ts"), script).unwrap();
    let options = build::Options {
        development: true,
        ..OPTIONS
    };
    let product = build::build_path(
        options,
        "account-chat",
        &app.path().join("app.contract"),
        true,
    )
    .unwrap();
    let driver = Driver::build_in(app.path().join("driver"));
    let device = simulator::Simulator::fresh_named("f3-account-actor-streamed-replies").unwrap();
    device.install(&product).unwrap();
    let peer = std::thread::spawn(move || {
        let (socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let mut peer = BufReader::new(socket);
        let mut line = String::new();
        loop {
            line.clear();
            assert_ne!(peer.read_line(&mut line).unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            assert!(!line.to_ascii_lowercase().starts_with("authorization:"));
        }
        let mut body = [0; 5];
        peer.read_exact(&mut body).unwrap();
        assert_eq!(&body, b"hello");
        write!(peer.get_mut(),"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nX-Content-Type-Options: nosniff\r\nTransfer-Encoding: chunked\r\n\r\n").unwrap();
        for part in ["a", "b", "c"] {
            write!(peer.get_mut(), "1\r\n{part}\r\n").unwrap();
        }
        assert_eq!(peer.read(&mut [0]).unwrap(), 0);
    });
    driver.drive(
        &device,
        &product.identifier,
        &[
            "launch",
            "tap Sign in",
            "sheet required",
            "wait Profile acct-a",
            "wait Reply abc",
            "tap Sign out",
            "wait Sign in",
            "gone Reply abc",
        ],
    );
    peer.join().unwrap();
}
