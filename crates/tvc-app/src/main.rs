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
mod view;

use slint::winit_030::winit::window::{Theme, WindowAttributes};
use tvc_core::cli::{self, CliCommand};
use tvc_core::{clock, log};

fn main() -> Result<(), slint::PlatformError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    let scheme = if has("--dark") { 1 } else if has("--light") { 2 } else { 0 };
    select_backend(scheme)?;

    #[cfg(debug_assertions)]
    let simulated = args.iter().find_map(|a| a.strip_prefix("--demo")).map(|scene| demo::backend(scene.trim_start_matches('=')));
    #[cfg(not(debug_assertions))]
    let simulated = None;
    let demo = simulated.is_some();
    let data_dir = if demo { std::env::temp_dir().join("thinkvision-control-demo") } else { platform::data_dir() };
    let parsed = cli::parse(&args);
    if parsed.command != CliCommand::Show {
        platform::console::attach(); // so command-line output reaches the calling terminal
    }
    if parsed.command == CliCommand::Help {
        println!("{}", cli::help());
        return Ok(());
    }

    tvc_core::display::remember_in(&data_dir);
    let backend = simulated.unwrap_or_else(controller::Backend::real);
    if parsed.command == CliCommand::List {
        list_displays(&(backend.list)(), parsed.json);
        return Ok(());
    }

    let _ = std::fs::create_dir_all(&data_dir);
    clock::set_utc_offset_source(localtime::utc_offset);
    log::init(&data_dir);
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::write(&format!("Panic: {info}")); // release builds abort right after
        default_hook(info);
    }));

    // `--get` always reads on its own connection: a forwarded command can't return output.
    let get = matches!(parsed.command, CliCommand::Get(_));
    let listener = if demo || get {
        None
    } else {
        match platform::instance::start(&args) {
            platform::instance::Start::Forwarded => return Ok(()),
            platform::instance::Start::Primary(l) => Some(l),
        }
    };

    let app = controller::Controller::new(backend, data_dir, scheme, demo);
    controller::install(app.clone());

    if let Some(listener) = listener {
        listener.listen(|args| {
            let _ = slint::invoke_from_event_loop(move || controller::with(|c| c.on_forwarded(args)));
        });
    }

    if parsed.command != CliCommand::Show {
        // A verb with no resident copy: connect once, run it, show the OSD, exit.
        app.start_headless(parsed);
    } else {
        // Also starts the retry burst and the display/power event watcher.
        app.start_resident(!(parsed.startup && app.background_mode()));
    }
    drop(app);

    slint::run_event_loop_until_quit()?;

    let controller = controller::uninstall();
    let exit_code = controller.as_ref().map_or(0, |c| c.exit_code());
    if let Some(c) = controller {
        c.shut_down();
    }
    if exit_code != 0 {
        std::process::exit(exit_code);
    }
    Ok(())
}

/// `--list`: name, connection and whether the app can control it.
fn list_displays(displays: &[tvc_core::display::DisplayInfo], json: bool) {
    let rows = displays.iter().map(|d| {
        if json {
            let connection = d.connection.label();
            format!(
                "{{\"name\":{},\"id\":{},\"connection\":{},\"builtIn\":{}}}",
                controller::json_str(&d.name),
                controller::json_str(&d.id),
                controller::json_str(connection),
                d.built_in
            )
        } else if d.built_in {
            format!("{} (built-in)", d.name)
        } else {
            [d.name.as_str(), d.connection.label()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")
        }
    });
    let rows: Vec<String> = rows.collect();
    match (json, rows.is_empty()) {
        (true, _) => println!("[{}]", rows.join(",")),
        (false, true) => println!("No display found"),
        (false, false) => println!("{}", rows.join("\n")),
    }
}

/// One winit hook for every window: the forced theme (developer flag) and the OSD's no-activate attributes.
fn select_backend(scheme: i32) -> Result<(), slint::PlatformError> {
    let theme = match scheme {
        1 => Some(Theme::Dark),
        2 => Some(Theme::Light),
        _ => None,
    };
    slint::BackendSelector::new()
        .with_winit_window_attributes_hook(move |attrs: WindowAttributes| {
            let attrs = if theme.is_some() { attrs.with_theme(theme) } else { attrs };
            if attrs.title == osd::TITLE { osd::attributes(attrs) } else { attrs }
        })
        .select()
}
