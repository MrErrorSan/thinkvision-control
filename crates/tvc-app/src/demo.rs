//! `--demo[=scene]`: simulated displays, for working on the UI without monitors. Scenes: none given = two monitors and
//! a laptop screen; `three`, `twins`, `one` (all with the laptop screen), `laptop` (only that), `none`, `looking` (never finishes), `off` (the HP's DDC/CI is off), `fixed` (off, then on after 15 s),
//! `plug` (the HP is plugged in after 8 s and out again after 20 s). `real` = the attached displays, without the changes a
//! normal start makes to this PC (links, start at sign-in, single copy). On Windows also the news about an update, with
//! the first scene's displays: `latest` (no news), `ready`, `admin` (ready, installed for the whole PC), `updated`, `failed`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tvc_core::display::{identify, Connection, DisplayInfo, Found};
use tvc_core::fake::FakeLink;

use crate::controller::Backend;

#[cfg(windows)]
pub fn update(scene: &str) -> Option<updater::View> {
    use updater::{Banner, View};
    let version = "0.1.0".to_string();
    let banner = match scene {
        "latest" => Banner::None,
        "ready" | "admin" => Banner::Ready(version),
        "updated" => Banner::Updated(version),
        "failed" => Banner::Failed(version),
        _ => return None,
    };
    Some(View { banner, automatic: true, installed: true, needs_admin: scene == "admin", ..View::default() })
}

pub fn backend(scene: &str) -> Backend {
    if scene == "real" {
        return Backend::real();
    }
    let found = |edid: &str, serial: &str, name: &str, connection, built_in| Found {
        edid_id: edid.into(),
        serial: Some(serial.into()).filter(|s: &String| !s.is_empty()),
        name: name.into(),
        connection,
        built_in,
        ddc: true,
        path: format!("demo-{edid}-{serial}"),
    };
    let hp = found("HPN3469", "CNK1", "HP E243", Connection::Hdmi, false);
    let hp2 = found("HPN3469", "CNK2", "HP E243", Connection::DisplayPort, false);
    let lenovo = found("LEN62A2", "V1", "P32p-20", Connection::DisplayPort, false);
    let other = found("DEL41D9", "D1", "DELL U2723QE", Connection::DisplayPort, false);
    let panel = found("AUODF87", "", "", Connection::Unknown, true);
    let scene = scene.to_string();
    let started = Instant::now();
    let list = {
        let scene = scene.clone();
        move || -> Vec<DisplayInfo> {
            let plugged = (8..20).contains(&started.elapsed().as_secs());
            let external = match scene.as_str() {
                "three" => vec![hp.clone(), lenovo.clone(), other.clone()],
                "twins" => vec![hp.clone(), hp2.clone()],
                "one" => vec![hp.clone()],
                "none" => return vec![],
                "laptop" => vec![],
                "looking" => loop {
                    std::thread::park();
                },
                "plug" if !plugged => vec![lenovo.clone()],
                _ => vec![hp.clone(), lenovo.clone()],
            };
            identify(external.into_iter().chain([panel.clone()]).collect())
        }
    };
    let links: Arc<Mutex<HashMap<String, FakeLink>>> = Arc::default();
    let open = move |info: &DisplayInfo| -> Box<dyn tvc_core::link::MonitorLink> {
        let mut links = links.lock().unwrap();
        let link = links.entry(info.id.clone()).or_insert_with(|| {
            let link = match info.edid_id.as_str() {
                _ if info.built_in => FakeLink::panel(),
                "LEN62A2" => FakeLink::new(),
                _ => FakeLink::e243(),
            };
            if info.edid_id == "HPN3469" && matches!(scene.as_str(), "off" | "fixed") {
                link.state().dead = true;
                if scene == "fixed" {
                    let link = link.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(15));
                        link.state().dead = false;
                    });
                }
            }
            link
        });
        Box::new(link.clone())
    };
    Backend { list: Arc::new(move || Ok(list())), open: Box::new(open) }
}
