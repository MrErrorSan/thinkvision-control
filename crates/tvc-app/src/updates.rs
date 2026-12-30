//! Joins crates/updater to the app: its names and keys, the copy of settings.json, and what the window and tray show.
//! Windows only. The contract with the setup (packaging/windows/ThinkVisionControl.iss) is in crates/updater/README.md.

use std::path::{Path, PathBuf};
use std::{fs, io};

use slint::SharedString;
use tvc_core::i18n::{tr, trf};
use tvc_core::log;
use updater::{Banner, Check, Config, Started, View};

use crate::platform::{data_dir, wide};
use crate::{App, Tray};

const REPO: &str = "MrErrorSan/thinkvision-control";
const NOW: &str = env!("CARGO_PKG_VERSION");

pub fn config() -> Config {
    // Both TVC_TEST_ variables are for a test build on this PC only; scripts/release.ps1 refuses one.
    let keys = option_env!("TVC_TEST_KEY").unwrap_or(include_str!("../update-keys.txt"));
    Config {
        app: "ThinkVisionControl",
        repo: REPO,
        // The AppId in packaging/windows/ThinkVisionControl.iss.
        app_id: "{C040F988-B1EE-407E-AAC8-81D5912B5E47}",
        version: NOW,
        keys: keys.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect(),
        state: data_dir().join("updates.json"),
        downloads: PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("ThinkVisionControl").join("update"),
        may_install: || {
            let kept = keep_settings(&data_dir());
            if let Err(e) = &kept {
                log::write(&format!("Update: not now, settings.json couldn't be copied: {e}"));
            }
            kept.is_ok()
        },
        test_feed: option_env!("TVC_TEST_FEED"),
    }
}

/// Call before the settings are read. None: a setup is at work and starts the app when it is done, so exit now.
pub fn start(open_window: bool) -> Option<Started> {
    let started = updater::start(config(), open_window)?;
    match &started.view().banner {
        Banner::Updated(v) => log::write(&format!("Update: this is the new version {v}")),
        Banner::Failed(v) => {
            log::write(&format!("Update: {v} didn't install"));
            if let Err(e) = put_settings_back(&data_dir()) {
                log::write(&format!("Update: settings.json couldn't be put back: {e}"));
            }
        }
        _ => {}
    }
    Some(started)
}

/// (settings.json, its copy). The new version may change the file in a way this one can't read.
fn settings_files(dir: &Path) -> (PathBuf, PathBuf) {
    (dir.join("settings.json"), dir.join("settings-before-update.json"))
}

fn keep_settings(dir: &Path) -> io::Result<()> {
    let (settings, copy) = settings_files(dir);
    let done = if settings.exists() { fs::copy(settings, copy).map(drop) } else { fs::remove_file(copy) };
    // Never saved any, so there is no older copy either.
    done.or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

fn put_settings_back(dir: &Path) -> io::Result<()> {
    let (settings, copy) = settings_files(dir);
    if copy.exists() {
        fs::copy(copy, settings)?;
    }
    Ok(())
}

pub fn show(view: &View, app: &App) {
    let unchecked = view.check == Check::Failed;
    let no_answer = || tr("Couldn't check for updates on GitHub.");
    let (kind, title, message) = match &view.banner {
        Banner::None => (0, String::new(), String::new()),
        Banner::Ready(v) => (
            1,
            trf("ThinkVision Control {0} is ready", &[v]),
            if view.needs_admin {
                tr("Windows will ask for an administrator.")
            } else {
                tr("It will be installed the next time ThinkVision Control starts.")
            },
        ),
        Banner::Updated(v) => (2, trf("ThinkVision Control was updated to {0}", &[v]), String::new()),
        Banner::Failed(v) => (
            3,
            trf("ThinkVision Control {0} didn't install", &[v]),
            if unchecked { no_answer() } else { trf("You still have ThinkVision Control {0}.", &[&NOW]) },
        ),
    };
    let result = match view.check {
        _ if !view.installed => tr("This copy doesn't update itself."),
        Check::Idle if kind == 1 || kind == 3 => title.clone(),
        Check::Idle => String::new(),
        Check::Checking => tr("Checking for updates…"),
        Check::UpToDate => tr("You have the latest version."),
        Check::Failed => no_answer(),
    };
    let kind = if view.dismissed || !view.installed { 0 } else { kind };
    if kind == 0 {
        app.set_update_open(false); // or the next news would open by itself
    }
    app.set_update_kind(kind);
    app.set_update_title(title.into());
    app.set_update_message(message.into());
    app.set_update_admin(view.needs_admin);
    app.set_update_result(result.into());
    app.set_updatable(view.installed);
    app.set_update_automatic(view.automatic);
    app.set_update_checking(view.check == Check::Checking);
}

pub fn show_in_tray(view: &View, tray: &Tray) {
    tray.set_update(if let Banner::Ready(v) = &view.banner { v.into() } else { SharedString::new() });
    tray.set_update_admin(view.needs_admin);
}

/// Opens the page of the version the news is about.
pub fn open_page(view: &View) {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let (Banner::Ready(v) | Banner::Updated(v) | Banner::Failed(v)) = &view.banner else { return };
    let (verb, url) = (wide("open"), wide(&format!("https://github.com/{REPO}/releases/tag/v{v}")));
    let null = std::ptr::null_mut();
    // SAFETY: NUL-terminated strings that outlive the call; the rest may be null.
    unsafe { ShellExecuteW(null, verb.as_ptr(), url.as_ptr(), null.cast(), null.cast(), SW_SHOWNORMAL) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// If this breaks, going back to the old version loses the user's settings, or brings back much older ones.
    #[test]
    fn a_failed_update_gets_the_settings_from_just_before_it() {
        let dir = std::env::temp_dir().join(format!("tvc-updates-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (settings, copy) = settings_files(&dir);
        keep_settings(&dir).unwrap(); // a first start has none
        put_settings_back(&dir).unwrap();
        assert!(!settings.exists());
        for text in ["old", "newer"] {
            fs::write(&settings, text).unwrap();
            keep_settings(&dir).unwrap();
            fs::write(&settings, "changed by the new version").unwrap();
            put_settings_back(&dir).unwrap();
            assert_eq!(fs::read_to_string(&settings).unwrap(), text);
        }
        fs::remove_file(&settings).unwrap();
        keep_settings(&dir).unwrap();
        assert!(!copy.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
