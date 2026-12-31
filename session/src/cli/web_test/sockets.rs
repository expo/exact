//! The page holds the WebSocket. Each outgoing frame names the ticket of the opening request.
use super::{Browser, CapabilityInfo, Problem, Requests, Work};
use contract_syntax::{SocketCheck, StreamEvent};
use exact_js_ibex::actor::sockets::SocketMessage;
use serde_json::json;

impl Requests {
    pub(super) fn socket(
        &self,
        browser: &mut dyn Browser,
        work: Work<CapabilityInfo>,
    ) -> Result<(), Problem> {
        let mut table = self.faults.lock();
        let ticket = work.capability.ticket;
        match work.method.as_str() {
            method @ ("SEND" | "SEND BINARY") => {
                // A deployment refuses every binary frame, so the page leaves out the bytes.
                let frame = if method == "SEND" {
                    let text = String::from_utf8(work.body);
                    SocketMessage::Text(text.map_err(|e| Problem::Failed(e.to_string()))?)
                } else {
                    SocketMessage::Binary(Vec::new())
                };
                table
                    .servers
                    .send(ticket, &frame)
                    .map_err(Problem::Failed)?;
                drop(table);
                self.socket_replies(browser)?;
            }
            "CLOSE" => table.servers.close(ticket),
            _ => {
                let open = if let Some(sched) = table.servers.open(ticket, &work.url) {
                    let events: Vec<_> = sched
                        .events
                        .iter()
                        .map(|(at, ev)| match ev {
                            StreamEvent::Value(t) => (*at, "value", t.as_str()),
                            StreamEvent::Close => (*at, "close", ""),
                            StreamEvent::Error => (*at, "error", ""),
                        })
                        .collect();
                    json!({"ticket":ticket,"events":events,"code":sched.code,"reactive":sched.deployment.is_some()})
                } else {
                    let why = format!("No server for {}. Add `answer socket`.", work.url);
                    table.error(why.clone());
                    json!({"ticket":ticket,"error":why})
                };
                drop(table);
                browser
                    .ask(&json!({"open_socket":open}))
                    .map_err(|e| Problem::browser("socket", e))?;
            }
        }

        Ok(())
    }

    pub(super) fn socket_replies(&self, browser: &mut dyn Browser) -> Result<(), Problem> {
        let replies: Vec<_> = self.faults.lock().servers.replies().collect();
        if !replies.is_empty() {
            browser
                .ask(&json!({"open_socket":{"replies":replies}}))
                .map_err(|e| Problem::browser("socket", e))?;
        }
        Ok(())
    }

    pub(super) fn check_socket(
        &self,
        browser: &mut dyn Browser,
        prefix: &str,
        check: &SocketCheck,
    ) -> Result<Option<String>, Problem> {
        let sent = browser
            .ask(&json!({"drain_socket_sent": true}))
            .map_err(|e| Problem::browser("socket sent", e))?;
        let mut table = self.faults.lock();
        if let Some(items) = sent["sent"].as_array() {
            for item in items {
                let url = item["url"].as_str().unwrap_or("").to_owned();
                if let Some(text) = item["text"].as_str() {
                    table
                        .servers
                        .record_sent(url, SocketMessage::Text(text.to_owned()));
                } else if let Some(bytes) = item["bytes"].as_array() {
                    let raw: Vec<u8> = bytes
                        .iter()
                        .filter_map(|v| v.as_u64().map(|n| n as u8))
                        .collect();
                    table.servers.record_sent(url, SocketMessage::Binary(raw));
                }
            }
        }
        table
            .servers
            .mismatch(prefix, check)
            .map_err(Problem::Failed)
    }
}
