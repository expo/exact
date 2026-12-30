use super::server::Server;
use exact_apple_tool::{build, simulator::Simulator, Result};
use exact_module_schema::local::vision::PACKAGE_ID;
use std::{fs, io::Cursor, path::Path, time::Duration};

const PHOTO: &[u8] = include_bytes!("../../../../modules/packages/vision/tests/corners.png");

fn app(dir: &Path, server: &Server, id: &str) -> Result<()> {
    fs::write(
        dir.join("app.json"),
        serde_json::json!({
            "app": {"id": id, "name": "Crop"},
            "packages": [PACKAGE_ID],
            "grants": ["fs.read app:/tmp/corners.png"],
        })
        .to_string(),
    )?;
    fs::write(
        dir.join("app.contract"),
        r#"use cropImage, VisionBox from "VISION"

component App:
  mutation invalid as shape string on failed(e):
    send cropped = cropImage(image="app:/tmp/corners.png", crop=VisionBox(x=2.4, y=1.2, width=4.5, height=3.6))
  mutation cropped as shape string then upload
  mutation status as shape number

  action prepare:
    send invalid = cropImage(image="app:/tmp/corners.png", crop=VisionBox(x=2, y=1, width=8, height=4))
  action upload:
    send status = sendPhoto(cropped ?? "")
  task start mount:
    after(1, prepare)
  view:
    text `${status ?? 0}`
"#.replace("VISION", PACKAGE_ID),
    )?;
    fs::write(
        dir.join("app.ts"),
        r#"import { fetch } from "exact:http"
export const grants = "net.fetch ORIGIN\nfs.read app:/tmp/picked"
export function sendPhoto(path: string): number {
  return fetch("ORIGIN/visitor", {
    method: "PUT", headers: {"Content-Type": "image/png"}, exactBodyFrom: path
  }).status
}
"#
        .replace("ORIGIN", &server.origin),
    )?;
    Ok(())
}

fn receive(server: &mut Server) -> Option<String> {
    let (path, mut socket) = server.next_within(Duration::from_secs(20))?;
    Server::answer(&mut socket, 201, b"");
    Some(path)
}

fn check(server: Server) {
    assert_eq!(server.received[0]["method"], "PUT");
    let bytes: Vec<u8> = serde_json::from_value(server.received[0]["body"].clone()).unwrap();
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let frame = reader.next_frame(&mut pixels).unwrap();
    // EXIF 6 turns the 7 × 9 file upright. The rectangle touches five columns and four rows.
    assert_eq!((frame.width, frame.height), (5, 4));
    let stride = frame.color_type.samples();
    let rgb = |i| &pixels[i * stride..][..3];
    assert_eq!(rgb(0), [255, 0, 0]);
    assert_eq!(rgb(4), [0, 255, 0]);
    assert_eq!(rgb(15), [0, 0, 255]);
    assert_eq!(rgb(19), [255, 255, 0]);
}

#[test]
#[ignore = "builds an app and sends the picture from AppKit"]
fn macos() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut server = Server::new();
    let tmp = tempfile::Builder::new()
        .prefix("dev.exact.crop-")
        .tempdir()?;
    let id = tmp.path().file_name().unwrap().to_str().unwrap();
    app(dir.path(), &server, id)?;
    let product = exact_macos::build_app(
        dir.path(),
        &exact_macos::MacosBuildOptions {
            unsigned: true,
            release: true,
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(tmp.path().join("corners.png"), PHOTO)?;
    let mut child = std::process::Command::new(product.executable)
        .arg("--exact-background")
        .spawn()?;
    let request = receive(&mut server);
    if child.try_wait()?.is_none() {
        child.kill()?;
    }
    child.wait()?;
    assert_eq!(request.as_deref(), Some("/visitor"));
    check(server);
    Ok(())
}

#[test]
#[ignore = "builds an app and sends the picture from the iOS simulator"]
fn ios() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut server = Server::new();
    app(dir.path(), &server, "dev.exact.crop")?;
    let product = build::build_simulator_app("crop", &dir.path().join("app.contract"))?;
    let mut device = Simulator::named("crop")?;
    device.install(&product)?;
    fs::write(
        device.documents(&product)?.join("../tmp/corners.png"),
        PHOTO,
    )?;
    let pid = device.start(&product, &[])?;
    let request = receive(&mut server);
    device.stop(pid)?;
    device.delete()?;
    assert_eq!(request.as_deref(), Some("/visitor"));
    check(server);
    Ok(())
}
