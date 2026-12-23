//! The command line stays English whatever the window's language. Its own process: the language is global, and the
//! unit tests compare English text.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tvc_core::engine::{Command, Engine, Event, Origin, Timing};
use tvc_core::i18n::{self, tr};
use tvc_core::link::{LinkError, LinkFailure, MonitorLink, VcpReading};
use tvc_core::profile::ProfileStore;

/// A monitor with brightness and contrast that takes every write.
struct Monitor(Arc<Mutex<u16>>);

impl MonitorLink for Monitor {
    fn connect(&mut self) -> Result<(), LinkFailure> {
        Ok(())
    }

    fn disconnect(&mut self) {}

    fn capabilities(&mut self) -> Result<String, LinkError> {
        Ok("(prot(monitor)type(LCD)vcp(10 12))".into())
    }

    fn read(&mut self, _code: u8) -> Result<VcpReading, LinkError> {
        Ok(VcpReading { current: *self.0.lock().unwrap(), max: 100 })
    }

    fn write(&mut self, _code: u8, value: u16) -> Result<(), LinkError> {
        *self.0.lock().unwrap() = value;
        Ok(())
    }
}

#[test]
fn command_line_answers_stay_english_in_another_language() {
    i18n::set_language("de");
    assert_eq!(tr("Brightness"), "Helligkeit", "the German catalog is loaded");
    assert_eq!(i18n::english(|| tr("Brightness")), "Brightness");

    let dir = std::env::temp_dir().join(format!("tvc-cli-english-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (tx, events) = mpsc::channel();
    let sink = move |e: Event| {
        if let Event::Result { origin, result, .. } = e {
            let _ = tx.send((origin, result.message));
        }
    };
    let link = Box::new(Monitor(Arc::new(Mutex::new(50))));
    let engine = Engine::spawn(link, ProfileStore::new(&dir, "", ""), dir.clone(), Timing::zero(), false, Box::new(sink));
    engine.send(Command::Connect);
    for origin in [Origin::Cli, Origin::Window] {
        engine.send(Command::Set { code: 0x10, value: 40, confirmed: false, origin });
    }
    let (done, flushed) = mpsc::channel();
    engine.send(Command::Flush(done));
    flushed.recv_timeout(Duration::from_secs(20)).unwrap();
    let answers: Vec<(Origin, String)> = events.try_iter().collect();
    engine.shutdown();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(answers, [(Origin::Cli, "Brightness 40".to_string()), (Origin::Window, "Helligkeit 40".to_string())]);
}
