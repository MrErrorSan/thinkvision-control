#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! ThinkVision Control. Command line: see `tvc_core::cli::help()` (`--help`). Developer flags: `--dark` /
//! `--light`, and in debug builds only `--demo` (simulated displays, data in the temp folder; see `demo`).
slint::include_modules!();

mod clipboard;
mod controller;
#[cfg(debug_assertions)]
mod demo;
mod localtime;
mod osd;
mod platform;
mod state;
mod tray;
#[cfg(windows)]
mod updates;
mod view;

use std::io::Write;

use slint::winit_030::winit::window::{Theme, WindowAttributes};
use platform::instance::{Reply, Start};
use tvc_core::cli::{self, CliCommand};
use tvc_core::{clock, log};

fn main() -> Result<(), slint::PlatformError> {
    // First: it may be one of the updater's own steps, which never gets past this.
    #[cfg(windows)]
    updater::handle_flags(&updates::config());

    let all: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| all.iter().any(|a| a == f);
    let scheme = if has("--dark") { 1 } else if has("--light") { 2 } else { 0 };

    #[cfg(all(windows, debug_assertions))]
    let demo_update = all.iter().find_map(|a| demo::update(a.strip_prefix("--demo=")?));
    #[cfg(debug_assertions)]
    let simulated = all.iter().find_map(|a| a.strip_prefix("--demo")).map(|scene| demo::backend(scene.trim_start_matches('=')));
    #[cfg(not(debug_assertions))]
    let simulated = None;
    let demo = simulated.is_some();
    // The developer flags are this exe's own, and the setup's word about an update is for the updater: the parser and
    // a running copy never see them.
    let own = |a: &str| {
        matches!(a, "--dark" | "--light")
            || cfg!(windows) && matches!(a, "--updated" | "--update-failed")
            || demo && a.starts_with("--demo")
    };
    let args: Vec<String> = all.into_iter().filter(|a| !own(a)).collect();
    let parsed = match cli::parse(&args) {
        Ok(parsed) => parsed,
        Err(e) => {
            platform::console::attach();
            eprintln!("{}", cli::usage_error(&e));
            std::process::exit(cli::EXIT_USAGE);
        }
    };
    if parsed.command != CliCommand::Show {
        platform::console::attach(); // so command-line output reaches the calling terminal
    }
    let text = match parsed.command {
        CliCommand::Help => Some(cli::help().to_string()),
        CliCommand::Version => Some(cli::version_line()),
        _ => None,
    };
    if let Some(text) = text {
        println!("{text}");
        return Ok(());
    }

    // Every verb goes to the open app when there is one, and prints its answer and exits with its code.
    let listener = if demo {
        None
    } else {
        match platform::instance::start(&args) {
            Start::Primary(listener) => Some(listener),
            Start::Forwarded(Some(reply)) => exit_with(reply),
            Start::Forwarded(None) if parsed.command == CliCommand::Show => return Ok(()),
            Start::Forwarded(None) => exit_with(controller::failure("Timed out: the open app didn't answer", 8, parsed.json)),
            Start::Busy => exit_with(controller::failure("Timed out: the open app is still busy with another command", 8, parsed.json)),
        }
    };

    let data_dir = if demo { std::env::temp_dir().join("thinkvision-control-demo") } else { platform::data_dir() };
    tvc_core::display::remember_in(&data_dir);
    let backend = simulated.unwrap_or_else(controller::Backend::real);
    if parsed.command == CliCommand::List {
        exit_with(controller::list_output((backend.list)(), parsed.json));
    }
    select_backend(scheme)?;
    // Wayland's app id (X11's WM_CLASS): lets the desktop match windows to thinkvision-control.desktop.
    #[cfg(target_os = "linux")]
    let _ = slint::set_xdg_app_id("thinkvision-control");

    let _ = std::fs::create_dir_all(&data_dir);
    clock::set_utc_offset_source(localtime::utc_offset);
    log::init(&data_dir);
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::write(&format!("Panic: {info}")); // release builds abort right after
        default_hook(info);
    }));

    log::write(format!("Start {} {}", env!("CARGO_PKG_VERSION"), args.join(" ")).trim_end());
    // Only a normal start installs an update, never a command-line verb. Before the settings are read: after an update
    // that failed, the old ones come back first.
    #[cfg(windows)]
    let started = if parsed.command == CliCommand::Show && !demo {
        let Some(started) = updates::start(!parsed.startup) else {
            log::write("Exit: the setup of an update starts the app again");
            return Ok(());
        };
        Some(started)
    } else {
        None
    };
    let app = controller::Controller::new(backend, data_dir, scheme, demo);
    controller::install(app.clone());

    if let Some(listener) = listener {
        listener.listen(|args, responder| {
            // Dropped unrun (the event loop has quit, or the controller is gone), the responder answers busy.
            let _ = slint::invoke_from_event_loop(move || controller::with(|c| c.on_forwarded(args, responder)));
        });
    }

    if parsed.command != CliCommand::Show {
        // A verb with no resident copy: connect once, run it, show the OSD, exit.
        app.start_headless(parsed, args.join(" "));
    } else {
        let open_window = !parsed.startup;
        #[cfg(windows)]
        let open_window = started.as_ref().map_or(open_window, |s| s.open_window);
        // Also starts the retry burst and the display/power event watcher.
        app.start_resident(open_window || !app.background_mode());
        #[cfg(windows)]
        if let Some(started) = started {
            controller::run_updater(started);
        }
        #[cfg(all(windows, debug_assertions))]
        if let Some(view) = demo_update {
            app.on_update(view);
        }
    }
    drop(app);

    slint::run_event_loop_until_quit()?;

    let controller = controller::uninstall();
    let exit_code = controller.as_ref().map_or(0, |c| c.exit_code());
    if let Some(c) = controller {
        c.shut_down();
    }
    log::write(&format!("Exit {exit_code}"));
    if exit_code != 0 {
        std::process::exit(exit_code);
    }
    Ok(())
}

/// Prints a command-line result and exits with its code.
fn exit_with(reply: Reply) -> ! {
    print!("{}", reply.stdout);
    eprint!("{}", reply.stderr);
    let _ = std::io::stdout().flush();
    std::process::exit(reply.exit)
}

/// Picks the language for text built in Rust: `chosen` (Settings → Language), else the OS's preferred languages.
/// Slint's own text follows through [`select_ui_language`] once a component exists.
pub fn set_language(chosen: Option<&str>) {
    let code = match chosen {
        Some(code) => code.to_string(),
        None => tvc_core::i18n::best_match(&sys_locale::get_locales().collect::<Vec<_>>()).to_string(),
    };
    tvc_core::i18n::set_language(&code);
    log::write(&format!("Language: {}", tvc_core::i18n::language()));
}

/// Applies the current language to the `.slint` text. Slint needs a component to exist first, so this runs after
/// each one is created; selecting the same language again is harmless.
pub fn select_ui_language() {
    if let Err(e) = slint::select_bundled_translation(tvc_core::i18n::language()) {
        log::write(&format!("Language: the window keeps English ({e:?})"));
    }
}

/// One winit hook for every window: the forced theme (developer flag), the OSD's no-activate attributes and, on
/// Linux, the launcher's activation token for the main window.
fn select_backend(scheme: i32) -> Result<(), slint::PlatformError> {
    let theme = match scheme {
        1 => Some(Theme::Dark),
        2 => Some(Theme::Light),
        _ => None,
    };
    slint::BackendSelector::new()
        .with_winit_window_attributes_hook(move |attrs: WindowAttributes| {
            let attrs = if theme.is_some() { attrs.with_theme(theme) } else { attrs };
            #[cfg(target_os = "linux")]
            let attrs = with_activation_token(attrs);
            osd::attributes(attrs)
        })
        .select()
}

/// A window other than the OSD takes the pending activation token, so Wayland compositors give it focus.
#[cfg(target_os = "linux")]
fn with_activation_token(attrs: WindowAttributes) -> WindowAttributes {
    use slint::winit_030::winit::platform::startup_notify::WindowAttributesExtStartupNotify;
    use slint::winit_030::winit::window::ActivationToken;
    if osd::creating() {
        return attrs;
    }
    match platform::instance::take_activation_token() {
        Some(token) => attrs.with_activation_token(ActivationToken::from_raw(token)),
        None => attrs,
    }
}
