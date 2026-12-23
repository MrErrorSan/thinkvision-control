//! What the app would offer for a monitor, for `scripts/check-profiles.py`. Reads one monitor per line,
//! `EDID id <tab> name <tab> capability string`, and writes one JSON object per line.

use std::io::BufRead;

use tvc_core::mccs;
use tvc_core::profile::{ProfileStore, SafetyClass};

fn main() {
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let mut fields = line.splitn(3, '\t');
        let (Some(id), Some(name), Some(raw)) = (fields.next(), fields.next(), fields.next()) else { continue };
        let caps = match mccs::parse(raw) {
            Ok(caps) => caps,
            Err(e) => {
                println!("{}", serde_json::json!({ "id": id, "error": e.to_string() }));
                continue;
            }
        };
        let store = ProfileStore::new(std::env::temp_dir().join("no-such-folder"), id, name);
        let controls: Vec<_> = store.resolve(&caps).into_values()
            .filter(|d| d.safety != SafetyClass::ReadOnlyUntilNamed)
            .map(|d| serde_json::json!({
                "code": d.code, "name": d.name, "safety": d.safety, "labels": d.value_labels, "listed": caps.vcp[&d.code],
            }))
            .collect();
        println!("{}", serde_json::json!({ "id": id, "controls": controls }));
    }
}
