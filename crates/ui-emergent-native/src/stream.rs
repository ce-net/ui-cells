//! Consume the exact snapshot/delta contract of ui_emergent::Manifest.
//! Each connection starts from a new snapshot, including after a service restart.
use serde_json::Value;
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read},
    sync::{mpsc, Arc},
    thread,
    time::Duration,
};

const MAX_FRAME: u64 = 12 * 1024 * 1024;
const ENDPOINT: &str = "http://127.0.0.1:7795/api/stream";

#[derive(Clone, Default)]
pub struct Snapshot {
    pub revision: u64,
    pub slots: BTreeMap<String, Arc<Value>>,
}

impl Snapshot {
    fn apply(&mut self, kind: &str, mut value: Value) -> Option<()> {
        let next = value.get("revision")?.as_u64()?;
        let key = match kind {
            "snapshot" if value["engine"] == "ui-emergent" => {
                self.slots.clear();
                "slots"
            }
            // watch subscribers may legitimately skip intermediate revisions.
            "delta" if self.revision > 0 && next > self.revision => {
                for id in value.get("left")?.as_array()? {
                    self.slots.remove(id.as_str()?);
                }
                "put"
            }
            _ => return None,
        };
        for item in value.get_mut(key)?.as_array_mut()?.drain(..) {
            self.slots
                .insert(item.get("id")?.as_str()?.to_owned(), Arc::new(item));
        }
        self.revision = next;
        Some(())
    }
}

// axum's json_data sends one JSON line per event. Reject incomplete or
// oversized records, then reconnect rather than applying a partial update.
fn frame(reader: &mut impl BufRead) -> Option<(String, Value)> {
    let mut input = reader.take(MAX_FRAME);
    let mut data = None;
    let mut kind = String::new();
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line).ok()? == 0 || !line.ends_with('\n') {
            return None;
        }
        let s = line.trim_end();
        if let Some(name) = s.strip_prefix("event:") {
            kind = name.trim().to_owned();
        } else if let Some(body) = s.strip_prefix("data:") {
            if data.is_some() {
                return None;
            }
            data = Some(serde_json::from_str(body).ok()?);
        } else if s.is_empty() && data.is_some() {
            return Some((kind, data?));
        }
    }
}

pub fn subscribe() -> mpsc::Receiver<Option<Snapshot>> {
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout_connect(Duration::from_secs(2))
            .timeout_read(Duration::from_secs(35))
            .build();
        loop {
            if let Ok(response) = agent
                .get(ENDPOINT)
                .set("Accept", "text/event-stream")
                .call()
            {
                let mut reader = BufReader::new(response.into_reader());
                let mut snap = Snapshot::default();
                while let Some((kind, value)) = frame(&mut reader) {
                    if snap.apply(&kind, value).is_none() {
                        break;
                    }
                    if tx.send(Some(snap.clone())).is_err() {
                        return;
                    }
                }
            }
            if tx.send(None).is_err() {
                break;
            }
            thread::sleep(Duration::from_secs(4));
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn applies_snapshot_changes_deletions_and_restart() {
        let mut input = &b": keep-alive\n\nid: 3\nevent: snapshot\ndata: {\"engine\":\"ui-emergent\",\"revision\":3,\"slots\":[{\"id\":\"a\"},{\"id\":\"b\"}]}\n\nevent: delta\r\ndata: {\"revision\":8,\"put\":[{\"id\":\"a\",\"status\":\"live\"},{\"id\":\"c\"}],\"left\":[\"b\"]}\r\n\r\n"[..];
        let mut state = Snapshot::default();
        for _ in 0..2 {
            let (kind, data) = frame(&mut input).unwrap();
            state.apply(&kind, data).unwrap();
        }
        assert_eq!(state.revision, 8);
        assert_eq!(state.slots.len(), 2);
        assert_eq!(state.slots["a"]["status"], "live");
        assert!(state.slots.contains_key("c"));
        assert!(!state.slots.contains_key("b"));
        assert!(state
            .apply(
                "delta",
                serde_json::json!({"revision":7,"put":[],"left":[]})
            )
            .is_none());
        state
            .apply(
                "snapshot",
                serde_json::json!({"engine":"ui-emergent","revision":1,"slots":[]}),
            )
            .unwrap();
        assert!(state.slots.is_empty());
        assert!(frame(&mut &b"event: snapshot\ndata: {}\n"[..]).is_none());
    }
    #[test]
    #[ignore = "requires running loopback ui-emergent"]
    fn live_native_stream() {
        let rx = subscribe();
        let first = rx.recv_timeout(Duration::from_secs(40)).unwrap().unwrap();
        assert!(first.slots.contains_key("business.earnings"));
        let next = rx.recv_timeout(Duration::from_secs(90)).unwrap().unwrap();
        assert!(next.revision > first.revision);
        println!(
            "{} slots, revisions {} -> {}",
            next.slots.len(),
            first.revision,
            next.revision
        );
    }
}
