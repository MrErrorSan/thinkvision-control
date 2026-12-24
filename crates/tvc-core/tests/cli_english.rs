//! What stays English whatever the window's language: the command line, the log, stored files and brand labels. Its own
//! process: the language is global, and the unit tests compare English text. Every test here runs in German.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tvc_core::engine::{Command, Engine, Event, Origin, Timing, WriteResult};
use tvc_core::i18n::{self, tr};
use tvc_core::link::{LinkError, LinkFailure, MonitorLink, VcpReading};
use tvc_core::profile::ProfileStore;

/// A monitor with the given capability string that takes every write.
struct Monitor {
    value: Arc<Mutex<u16>>,
    capabilities: &'static str,
}

impl MonitorLink for Monitor {
    fn connect(&mut self) -> Result<(), LinkFailure> {
        Ok(())
    }

    fn disconnect(&mut self) {}

    fn capabilities(&mut self) -> Result<String, LinkError> {
        Ok(self.capabilities.into())
    }

    fn read(&mut self, _code: u8) -> Result<VcpReading, LinkError> {
        Ok(VcpReading { current: *self.value.lock().unwrap(), max: 100 })
    }

    fn write(&mut self, _code: u8, value: u16) -> Result<(), LinkError> {
        *self.value.lock().unwrap() = value;
        Ok(())
    }
}

/// An empty folder for one test, removed at its end.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tvc-english-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The results of `commands` on a monitor with this EDID id, in German.
fn results(dir: &Path, edid_id: &str, capabilities: &'static str, commands: Vec<Command>) -> Vec<(Origin, WriteResult)> {
    i18n::set_language("de");
    let (tx, events) = mpsc::channel();
    let sink = move |e: Event| {
        if let Event::Result { origin, result, .. } = e {
            let _ = tx.send((origin, result));
        }
    };
    let link = Box::new(Monitor { value: Arc::new(Mutex::new(50)), capabilities });
    let engine = Engine::spawn(link, ProfileStore::new(dir, edid_id, ""), dir.to_path_buf(), Timing::zero(), false, Box::new(sink));
    engine.send(Command::Connect);
    commands.into_iter().for_each(|c| engine.send(c));
    let (done, flushed) = mpsc::channel();
    engine.send(Command::Flush(done));
    flushed.recv_timeout(Duration::from_secs(20)).unwrap();
    let answers = events.try_iter().collect();
    engine.shutdown();
    answers
}

fn set(code: u8, value: u16, origin: Origin) -> Command {
    Command::Set { code, value, confirmed: false, origin }
}

#[test]
fn command_line_answers_stay_english_in_another_language() {
    i18n::set_language("de");
    assert_eq!(tr("Brightness"), "Helligkeit", "the German catalog is loaded");
    assert_eq!(i18n::english(|| tr("Brightness")), "Brightness");

    let dir = Folder::new("cli");
    let answers = results(&dir.0, "", "(prot(monitor)type(LCD)vcp(10 12))",
        vec![set(0x10, 40, Origin::Cli), set(0x10, 40, Origin::Window)]);

    let answers: Vec<_> = answers.into_iter().map(|(origin, r)| (origin, r.message)).collect();
    assert_eq!(answers, [(Origin::Cli, "Brightness 40".to_string()), (Origin::Window, "Helligkeit 40".to_string())]);
}

/// A brand's own words ("Movie") are what its menu says, so they aren't translated, also where the general profile
/// has the same word.
#[test]
fn brand_labels_stay_as_the_brand_writes_them() {
    let dir = Folder::new("brand");
    let movie = |edid_id| results(&dir.0, edid_id, "(vcp(10 DC(02 03)))", vec![set(0xDC, 3, Origin::Window)]).remove(0).1.message;

    assert_eq!(movie("XYZ0001"), "Bildmodus → Film");
    assert_eq!(movie("HPN0001"), "Bildmodus → Movie");
}

/// The log is read by whoever helps the user.
#[test]
fn a_result_has_its_english_text_for_the_log() {
    let dir = Folder::new("log");
    let answers = results(&dir.0, "", "(vcp(10 12))", vec![set(0x10, 40, Origin::Window), set(0xCA, 1, Origin::Window)]);

    let texts: Vec<_> = answers.iter().map(|(_, r)| (r.message.as_str(), r.log.as_str())).collect();
    assert_eq!(texts[0], ("Helligkeit 40", "Brightness 40"));
    assert_eq!(texts[1].1, "0xCA is never written.");
    assert_ne!(texts[1].0, texts[1].1);
}

/// The file outlives a change of language.
#[test]
fn an_accepted_suggestion_is_stored_without_translated_text() {
    i18n::set_language("de");
    let dir = Folder::new("overlay");
    let store = ProfileStore::new(&dir.0, "HPN0001", "");
    let caps = tvc_core::mccs::parse("(vcp(EA(00 01)))").unwrap();

    store.accept(&store.resolve(&caps)[&0xEA]).unwrap();

    let text = std::fs::read_to_string(dir.0.join("profile.user.json")).unwrap();
    assert!(text.contains("Dynamic Contrast") && !text.contains("Monitore"), "{text}");
}
