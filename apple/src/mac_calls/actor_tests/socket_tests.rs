//! The sockets of a worker's actor, over a stand-in for the host.
use super::*;
use exact_js_api::StatelessGrants;
use std::sync::Mutex;
use std::time::Duration;

/// The actor answers each message, and opens another socket when one closes.
const APP: &str = r#"
let heard = "";
const ask = (name, ...args) => __exact_turn_host("@actor." + name, ...args);
const run = (id, kind, data, code) => {
  heard += kind + ":" + data + code + ";";
  if (kind === "message") ask("send", id, "echo " + data);
};
export function count(input) {
  if (input === "open") ask("open", "wss://a.example.test/live", "v2,v1", run);
  if (input === "bytes") ask("send", 1, new Uint8Array([1, 2]));
  if (input === "close") ask("close", 1, 3001, "bye");
  return heard.split(";").length - 1;
}
export function __exactLocalPump() { return false; }
export function plain() { return 1; }
"#;

type Event = unsafe extern "C" fn(*const c_void, u8, u16, *const u8, usize);

/// The commands that reached one stand-in socket, and the way back.
struct Server {
    out: *const c_void,
    event: Event,
    log: mpsc::Sender<String>,
}
unsafe impl Send for Server {}

/// The stand-in can take no context, so each test finds its own by the head of its socket.
static SERVERS: Mutex<Vec<(std::thread::ThreadId, mpsc::Sender<Server>)>> = Mutex::new(vec![]);
