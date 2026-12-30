//! The UI-thread side of the app. Owns what the window, tray, hotkeys and OSD show, turns their actions into engine
//! commands, and routes engine events back by origin: window → card notes and toasts; hotkey, tray, CLI → OSD.
//! Every display has its own engine; `engines[i]` belongs to `State::displays[i]`.
//!
//! Background-mode rules (measured on Slint): the main window is dropped on
//! close and rebuilt on open; values are pushed into it only while it is shown; the OSD window is kept.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use tvc_core::cli::{self as tvc_cli, CliCommand, GetTarget, Parsed};
use tvc_core::crash::Marker;
use tvc_core::display::DisplayInfo;
use tvc_core::engine::{
    Command, Engine, EngineHandle, Event, FinderEvent, MonitorStatus, Origin, PowerState, WriteOutcome, WriteResult,
};
use tvc_core::hotkey::{Action, Gesture};
use tvc_core::i18n::{self, tr, trf, trn};
use tvc_core::link::{LinkFailure, MonitorLink};
use tvc_core::log;
use tvc_core::profile::{ControlDefinition, ControlKind, ProfileStore, SafetyClass, Section};
use tvc_core::result::ResultKind;
use tvc_core::schedule::{self, AutoMode};
use tvc_core::store::{display_dir, BackupStore, CapabilitiesCache, Preset, SettingsStore, Target, ALL_DISPLAYS};

use crate::localtime;
use crate::osd::{Content, OsdHost, Rect};
use crate::platform;
use crate::platform::instance::{Reply, Responder};
use crate::platform::monitor_events::SystemEvent;
use crate::state::{Display, FinderState, SetupRun, Shown, State};
use crate::view::{self, glyph, BRIGHTNESS, COLOUR_MODE, CONTRAST, INPUT};
use crate::{App, Dialog, MainWindow, Severity, ShortcutEditor, Tray};

#[cfg(windows)]
const STARTED_AFTER: Duration = Duration::from_secs(2);
const POLL_EVERY: Duration = Duration::from_secs(3);
/// Looks for displays while the window is open, for the times the OS doesn't say one came or went.
const SCAN_EVERY: Duration = Duration::from_secs(5);
/// More looks after a display event: a dock can take seconds to bring its displays up.
const SCAN_AGAIN: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(8)];
const BANNER_HOLD: Duration = Duration::from_secs(1);
const KEY_DEBOUNCE: Duration = Duration::from_millis(300);
const TOAST_FOR: Duration = Duration::from_millis(2500);
const HOTKEY_STEP: i32 = 5;
/// What Windows does to a laptop's screen per press.
const BRIGHTNESS_KEY_STEP: i32 = 10;
const KEY_REPEAT: Duration = Duration::from_millis(300);
const AUTO_EVERY: Duration = Duration::from_secs(60);
/// A laptop brightness change this soon after the app set it is the app's own.
const OWN_CHANGE: Duration = Duration::from_secs(1);
/// A command-line verb gives up this long after it starts...
const CLI_LIMIT: Duration = Duration::from_secs(10);
/// ...or this long when a display it is for has no cached capabilities: the connect reads them from the monitor.
const CLI_LIMIT_COLD: Duration = Duration::from_secs(20);
/// After a setup fix ran: long enough for the facts lookup and a reconnect.
const SETUP_CHECK_AFTER: Duration = Duration::from_secs(4);

thread_local! {
    static APP: RefCell<Option<Rc<Controller>>> = const { RefCell::new(None) };
}

/// Runs `f` with the controller, if it exists (callbacks can arrive during shutdown).
pub fn with(f: impl FnOnce(&Rc<Controller>)) {
    if let Some(c) = APP.with(|a| a.borrow().clone()) {
        f(&c);
    }
}

pub fn install(c: Rc<Controller>) {
    APP.with(|a| *a.borrow_mut() = Some(c));
}

pub fn uninstall() -> Option<Rc<Controller>> {
    APP.with(|a| a.borrow_mut().take())
}

/// Checks for updates once the app has run for a moment. Only then does this version count as started, and the setup
/// deletes the old one: the window and the tray icon are made after the event loop starts, and that must have worked.
#[cfg(windows)]
pub fn run_updater(started: updater::Started) {
    with(|c| {
        c.on_update(started.view().clone());
        *c.started.borrow_mut() = Some(started);
    });
    slint::Timer::single_shot(STARTED_AFTER, || {
        with(|c| {
            let Some(started) = c.started.take() else { return };
            let updater = started.run(|view| {
                let _ = slint::invoke_from_event_loop(move || with(|c| c.on_update(view)));
            });
            *c.updater.borrow_mut() = Some(updater);
        })
    });
}

type OpenLink = dyn Fn(&DisplayInfo) -> Box<dyn MonitorLink>;

/// Where displays come from: the OS, or the demo. `list` fails when the OS can't list displays at all.
pub struct Backend {
    pub list: Arc<dyn Fn() -> Result<Vec<DisplayInfo>, String> + Send + Sync>,
    pub open: Box<OpenLink>,
}

impl Backend {
    pub fn real() -> Self {
        Self { list: Arc::new(tvc_ddc::try_displays), open: Box::new(tvc_ddc::open) }
    }
}

struct EditorState {
    action: Action,
    original: String,
    /// The gesture text being proposed ("" = cleared).
    result: String,
    held: (bool, bool, bool, bool),
}

struct Running {
    engine: EngineHandle,
    marker: Marker,
}

/// What the PC is doing; sent to every engine, also to one started later.
#[derive(Default)]
struct Power {
    display_off: bool,
    locked: bool,
    suspended: bool,
}

impl Power {
    fn note(&mut self, state: PowerState) {
        match state {
            PowerState::DisplayOff => self.display_off = true,
            PowerState::DisplayOn => self.display_off = false,
            PowerState::Locked => self.locked = true,
            PowerState::Unlocked => self.locked = false,
            PowerState::Suspending => self.suspended = true,
            PowerState::Resumed => self.suspended = false,
        }
    }

    fn states(&self) -> impl Iterator<Item = PowerState> {
        [(self.display_off, PowerState::DisplayOff), (self.locked, PowerState::Locked), (self.suspended, PowerState::Suspending)]
            .into_iter()
            .filter_map(|(on, state)| on.then_some(state))
    }
}

/// The engines the watcher thread tells about power changes directly: the UI thread may not run again before sleep.
#[derive(Default)]
struct Wires {
    senders: Vec<Sender<Command>>,
    power: Power,
}

/// The command-line verb being run, here (headless) or for a launch that forwarded it; one at a time.
struct Job {
    json: bool,
    /// A write verb: its timeout answers in the write result's shape.
    write: bool,
    /// Tells this job's late answers from the next job's.
    seq: u64,
    /// The launch waiting for the result; None: this process prints it.
    reply: Option<Responder>,
    /// The command line as typed, for the log.
    args: String,
}

/// One display's part of a command-line result.
struct Line {
    display: usize,
    text: String,
    json: String,
    exit: i32,
}

/// The command-line writes sent and not answered yet, as (display, job). A display answers each write once, in order,
/// so an answer that comes after its job timed out isn't taken for the next job's.
#[derive(Default)]
struct Owed(VecDeque<(usize, u64)>);

impl Owed {
    fn sent(&mut self, display: usize, job: u64) {
        self.0.push_back((display, job));
    }

    /// `display` answered: the job that was for.
    fn answered(&mut self, display: usize) -> Option<u64> {
        let at = self.0.iter().position(|(d, _)| *d == display)?;
        self.0.remove(at).map(|(_, job)| job)
    }
}

type Pending = Box<dyn FnOnce(&Rc<Controller>)>;

pub struct Controller {
    backend: Backend,
    engines: RefCell<Vec<Option<Running>>>,
    wires: Arc<Mutex<Wires>>,
    data_dir: PathBuf,
    store: SettingsStore,
    st: RefCell<State>,
    window: RefCell<Option<MainWindow>>,
    osd: Rc<RefCell<OsdHost>>,
    tray: RefCell<Option<Tray>>,
    /// Looks for a tray host before the tray is created (`tray_host_ready`).
    #[cfg(target_os = "linux")]
    tray_wait: slint::Timer,
    hotkeys: RefCell<Option<platform::hotkeys::Hotkeys>>,
    confirm: RefCell<Option<Pending>>,
    /// Confirms asked while another was open, shown in turn once it is answered.
    dialogs: RefCell<VecDeque<(Dialog, Pending)>>,
    editor: RefCell<Option<EditorState>>,
    poll: slint::Timer,
    scan_timer: slint::Timer,
    scanning: Cell<bool>,
    /// A look was asked for while one was running: its answer may already be out of date.
    scan_again: Cell<bool>,
    banner_hold: slint::Timer,
    /// "Try again" shows progress until this runs out; pressed again, it starts over.
    retry_timer: slint::Timer,
    toast: slint::Timer,
    /// By (row's display, code).
    debounce: RefCell<HashMap<(i32, u8), slint::Timer>>,
    scheme: i32,
    /// `--demo`: never touch the real autostart entry.
    demo: bool,
    /// A one-shot CLI run with no resident app: exit after the OSD.
    headless: Cell<bool>,
    /// A headless `--get`: change nothing, not even the settings file.
    read_only: Cell<bool>,
    /// A headless `--get` of one setting: the code it reads.
    get_code: Cell<Option<u8>>,
    /// Verbs waiting for the displays to be found and answer.
    pending_cli: RefCell<Vec<Parsed>>,
    /// The headless run's results so far, and how many displays owe one.
    lines: RefCell<(usize, Vec<Line>)>,
    watcher: RefCell<Option<platform::monitor_events::Watcher>>,
    job: RefCell<Option<Job>>,
    job_timer: slint::Timer,
    job_seq: Cell<u64>,
    owed: RefCell<Owed>,
    /// Process exit code for a headless run.
    exit_code: Cell<i32>,
    auto_timer: slint::Timer,
    /// The displays the last shortcut, tray or command-line action went to, and whether one of them refused it: the
    /// OSD sums them up.
    asked: RefCell<(Vec<usize>, bool)>,
    laptop: Laptop,
    /// Runs while a keyboard's brightness key is held.
    key_repeat: slint::Timer,
    /// Until `run_updater` runs it.
    #[cfg(windows)]
    started: RefCell<Option<updater::Started>>,
    /// None while no updater runs: at first, in a command-line run, and in the demo.
    #[cfg(windows)]
    updater: RefCell<Option<updater::Updater>>,
    #[cfg(windows)]
    update: RefCell<Option<updater::View>>,
}

/// The laptop screen's brightness, while its keys move the monitors too.
#[derive(Default)]
struct Laptop {
    watching: Cell<bool>,
    /// The last one heard of, in percent.
    level: Cell<Option<i32>>,
    /// When the app itself last changed it: monitors don't follow that.
    ours: Cell<Option<Instant>>,
}

impl Controller {
    pub fn new(backend: Backend, data_dir: PathBuf, scheme: i32, demo: bool) -> Rc<Self> {
        let store = SettingsStore::new(&data_dir);
        let settings = store.load();
        crate::set_language(settings.language.as_deref());
        Rc::new(Self {
            backend,
            engines: RefCell::new(vec![]),
            wires: Arc::default(),
            data_dir,
            store,
            st: RefCell::new(State::new(settings)),
            window: RefCell::new(None),
            osd: Rc::new(RefCell::new(OsdHost::default())),
            tray: RefCell::new(None),
            #[cfg(target_os = "linux")]
            tray_wait: slint::Timer::default(),
            hotkeys: RefCell::new(None),
            confirm: RefCell::new(None),
            dialogs: RefCell::default(),
            editor: RefCell::new(None),
            poll: slint::Timer::default(),
            scan_timer: slint::Timer::default(),
            scanning: Cell::new(false),
            scan_again: Cell::new(false),
            banner_hold: slint::Timer::default(),
            retry_timer: slint::Timer::default(),
            toast: slint::Timer::default(),
            debounce: RefCell::new(HashMap::new()),
            scheme,
            demo,
            headless: Cell::new(false),
            read_only: Cell::new(false),
            get_code: Cell::new(None),
            pending_cli: RefCell::new(vec![]),
            lines: RefCell::default(),
            watcher: RefCell::new(None),
            job: RefCell::new(None),
            job_timer: slint::Timer::default(),
            job_seq: Cell::new(0),
            owed: RefCell::default(),
            exit_code: Cell::new(0),
            auto_timer: slint::Timer::default(),
            asked: RefCell::default(),
            laptop: Laptop::default(),
            key_repeat: slint::Timer::default(),
            #[cfg(windows)]
            started: RefCell::default(),
            #[cfg(windows)]
            updater: RefCell::default(),
            #[cfg(windows)]
            update: RefCell::default(),
        })
    }

    pub fn background_mode(&self) -> bool {
        self.st.borrow().settings.background_mode
    }

    pub fn exit_code(&self) -> i32 {
        self.exit_code.get()
    }

    /// Stops every engine. An orderly exit, even one that cut a capability read short, is not a crash.
    pub fn shut_down(self: Rc<Self>) {
        // Closed in its first moments, but in order: this version works. The setup looks every 0.1 s.
        #[cfg(windows)]
        if let Some(started) = self.started.take() {
            started.run(|_| {});
            std::thread::sleep(Duration::from_millis(300));
        }
        let engines: Vec<Running> = self.engines.borrow_mut().drain(..).flatten().collect();
        std::thread::scope(|s| {
            for running in engines {
                s.spawn(move || {
                    running.engine.shutdown();
                    running.marker.clear();
                });
            }
        });
    }

    fn send(&self, display: usize, command: Command) {
        let writes = matches!(
            command,
            Command::Set { .. } | Command::Step { .. } | Command::DragTo { .. } | Command::EndDrag { .. } | Command::ApplyPreset { .. }
        );
        if writes && self.st.borrow().displays[display].info.built_in {
            self.laptop.ours.set(Some(Instant::now()));
        }
        if let Some(Some(running)) = self.engines.borrow().get(display) {
            running.engine.send(command);
        }
    }

    fn send_all(&self, command: Command) {
        for running in self.engines.borrow().iter().flatten() {
            running.engine.send(command.clone());
        }
    }

    // ---------------------------------------------------------------------------------------------------------
    // Displays

    /// Looks for displays off the UI thread, then [`Self::apply_scan`].
    fn scan(&self) {
        if self.scanning.replace(true) {
            self.scan_again.set(true);
            return;
        }
        let list = self.backend.list.clone();
        std::thread::spawn(move || {
            static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            let found = list().unwrap_or_else(|e| {
                if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    log::write(&format!("Can't list displays: {e}"));
                }
                vec![]
            });
            let _ = slint::invoke_from_event_loop(move || {
                with(|c| {
                    c.scanning.set(false);
                    if c.scan_again.replace(false) {
                        c.scan();
                    }
                    c.apply_scan(found);
                })
            });
        });
    }

    fn asleep(&self) -> bool {
        self.wires.lock().is_ok_and(|w| w.power.states().next().is_some())
    }

    /// While the displays are off or the PC sleeps, the OS may list none of them: look again on wake instead.
    fn scan_unless_asleep(&self) {
        if !self.asleep() {
            self.scan();
        }
    }

    fn apply_scan(self: &Rc<Self>, found: Vec<DisplayInfo>) {
        let mut start = self.note_displays(found);
        // Also those a command-line run listed but didn't need, now that the app stays.
        let engines = self.engines.borrow();
        let running = |i: usize| engines.get(i).is_some_and(Option::is_some);
        start.extend(self.st.borrow().present().into_iter().filter(|i| !running(*i) && !start.contains(i)).collect::<Vec<_>>());
        drop(engines);
        if !start.is_empty() {
            self.arm_banner_hold();
        }
        for i in start {
            self.start_engine(i);
            if self.window.borrow().is_some() {
                self.send(i, Command::KeepTrying(true));
            }
        }
        self.flush_cli();
        self.update_tray();
        self.render();
    }

    /// Updates the list of displays; returns the ones that are new or back.
    fn note_displays(&self, found: Vec<DisplayInfo>) -> Vec<usize> {
        let mut st = self.st.borrow_mut();
        st.scanned = true;
        for d in st.displays.iter_mut().filter(|d| d.present && found.iter().all(|f| f.id != d.info.id)) {
            log::write(&format!("{} was unplugged", d.info.name));
            d.present = false;
        }
        let mut changed = vec![];
        for info in found {
            match st.displays.iter().position(|d| d.info.id == info.id) {
                Some(i) if st.displays[i].present && st.displays[i].info.path == info.path => st.displays[i].info = info,
                Some(i) => {
                    log::write(&format!("{} is back ({})", info.name, info.connection.label()));
                    st.displays[i].plugged_in_again(info);
                    changed.push(i);
                }
                None => {
                    log::write(&format!("Found {} ({}, {})", info.name, info.edid_id, info.connection.label()));
                    let display = Display::new(info, &self.data_dir);
                    changed.push(st.add(display));
                }
            }
        }
        changed
    }

    /// Connects display `i`: starts its engine, or wakes the one it had before it was unplugged.
    fn start_engine(&self, i: usize) {
        let mut engines = self.engines.borrow_mut();
        if engines.len() <= i {
            engines.resize_with(i + 1, || None);
        }
        if let Some(running) = &engines[i] {
            running.engine.send(Command::RecheckAfterEvent);
            return;
        }
        let info = self.st.borrow().displays[i].info.clone();
        let dir = display_dir(&self.data_dir, &info.id, &info.edid_id);
        let _ = std::fs::create_dir_all(&dir);
        // A marker left by a crash during a risky monitor operation starts this display in safe mode; one of a copy
        // still running (a command-line run, the open app) is not a crash.
        let left = Marker::left_over(&dir, platform::process_alive);
        for l in &left {
            log::write(&format!("Safe mode for {}: crashed during {}", info.name, l.operation));
            // A command-line run leaves it for the app, which is where the banner says so and offers the way out.
            if !self.headless.get() {
                l.clear();
            }
        }
        let safe_mode = !left.is_empty();
        let marker = Marker::new(&dir);
        let profiles = ProfileStore::for_display(&dir, &info);
        let timing = profiles.profile().timing.clone();
        let sink = Box::new(move |event| {
            let _ = slint::invoke_from_event_loop(move || with(|c| c.on_event(i, event)));
        });
        let engine = Engine::spawn((self.backend.open)(&info), profiles, dir, timing, safe_mode, sink);
        if let Ok(mut wires) = self.wires.lock() {
            wires.power.states().for_each(|p| engine.send(Command::Power(p)));
            wires.senders.push(engine.sender());
        }
        // `--get brightness` reads only that code.
        engine.send(self.get_code.get().map_or(Command::Connect, |code| Command::ConnectReading(vec![code])));
        if !self.headless.get() {
            engine.send(Command::RequestReconnect);
        }
        engines[i] = Some(Running { engine, marker });
    }

    fn pick_display(self: &Rc<Self>, display: i32) {
        {
            let mut st = self.st.borrow_mut();
            let id = match st.displays.get(display as usize) {
                Some(d) => d.info.id.clone(),
                None if display == view::EVERY => ALL_DISPLAYS.to_string(),
                None => return,
            };
            st.settings.selected = id;
            st.groups.clear();
        }
        self.save_file();
        self.refresh_shown();
        self.refresh_setup_hints();
        self.update_tray();
        self.auto_tick(); // the schedule may follow the chosen display
        self.render();
    }

    /// Re-reads what the Display tab shows, for the displays shown.
    fn refresh_shown(&self) {
        let st = self.st.borrow();
        for i in st.shown_displays() {
            self.send(i, Command::Refresh(st.displays[i].display_codes()));
        }
    }

    // ---------------------------------------------------------------------------------------------------------
    // Lifecycle

    /// A resident start: tray and hotkeys per settings, connect, then the window unless starting to the tray.
    pub fn start_resident(self: &Rc<Self>, show_window: bool) {
        self.headless.set(false);
        self.read_only.set(false);
        self.get_code.set(None);
        if self.watcher.borrow().is_none() {
            // First resident start (also a headless run turned resident): retry burst and display/power events.
            self.send_all(Command::RequestReconnect);
            let wires = self.wires.clone();
            let watcher = platform::monitor_events::watch(move |event| {
                let power = match event {
                    #[cfg(any(windows, target_os = "macos"))]
                    SystemEvent::DisplayOff => Some(PowerState::DisplayOff),
                    #[cfg(any(windows, target_os = "macos"))]
                    SystemEvent::DisplayOn => Some(PowerState::DisplayOn),
                    SystemEvent::Locked => Some(PowerState::Locked),
                    SystemEvent::Unlocked => Some(PowerState::Unlocked),
                    SystemEvent::Suspending => Some(PowerState::Suspending),
                    SystemEvent::Resumed => Some(PowerState::Resumed),
                    _ => None,
                };
                if let Ok(mut wires) = wires.lock() {
                    let command = match (power, &event) {
                        (Some(p), _) => {
                            wires.power.note(p);
                            Some(Command::Power(p))
                        }
                        (None, SystemEvent::DisplayChanged) => Some(Command::RecheckAfterEvent),
                        _ => None,
                    };
                    for tx in &wires.senders {
                        if let Some(command) = &command {
                            let _ = tx.send(command.clone());
                        }
                    }
                }
                let _ = slint::invoke_from_event_loop(move || with(|c| c.on_system_event(event)));
            });
            *self.watcher.borrow_mut() = Some(watcher);
            if !self.demo {
                platform::url_scheme::register();
            }
        }
        self.scan();
        self.apply_settings();
        if show_window {
            self.show_window();
        } else if self.window.borrow().is_none() {
            platform::efficiency::set_window_visible(false);
        }
        self.arm_banner_hold();
        self.auto_tick(); // for displays a command-line run connected already
    }

    fn on_system_event(self: &Rc<Self>, event: SystemEvent) {
        match event {
            #[cfg(windows)]
            SystemEvent::ThemeChanged => self.update_tray(),
            #[cfg(windows)]
            SystemEvent::SessionEnding => {
                log::write("Closing: Windows asked (sign-out, shutdown or an installer)");
                self.quit();
            }
            #[cfg(any(windows, target_os = "macos"))]
            SystemEvent::DisplayOff => {}
            SystemEvent::Locked | SystemEvent::Suspending => {}
            #[cfg(any(windows, target_os = "macos"))]
            SystemEvent::DisplayOn => self.scan_after_wake(),
            SystemEvent::DisplayChanged | SystemEvent::Unlocked | SystemEvent::Resumed => self.scan_after_wake(),
        }
    }

    fn scan_after_wake(&self) {
        self.scan_unless_asleep();
        for delay in SCAN_AGAIN {
            slint::Timer::single_shot(delay, || with(|c| c.scan_unless_asleep()));
        }
    }

    /// One CLI command without a resident app: connect once, run, show the OSD, exit.
    pub fn start_headless(self: &Rc<Self>, parsed: Parsed, args: String) {
        self.headless.set(true);
        self.read_only.set(matches!(parsed.command, CliCommand::Get(_)));
        self.get_code.set(match parsed.command {
            CliCommand::Get(GetTarget::Brightness) => Some(BRIGHTNESS),
            CliCommand::Get(GetTarget::Contrast) => Some(CONTRAST),
            CliCommand::Get(GetTarget::Input) => Some(INPUT),
            CliCommand::Get(GetTarget::ColourMode) => Some(COLOUR_MODE),
            _ => None,
        });
        let found = match (self.backend.list)() {
            Ok(found) => found,
            Err(e) => {
                *self.job.borrow_mut() = Some(Job { json: parsed.json, write: false, seq: 0, reply: None, args });
                return self.fail(&format!("Can't list displays: {e}"), 1);
            }
        };
        self.note_displays(found);
        // A name that fits several displays is refused in `run_cli`.
        self.cli_targets(&parsed).unwrap_or_default().into_iter().for_each(|i| self.start_engine(i));
        self.begin_job(parsed, args, None);
    }

    /// Starts a command-line verb; its time limit starts now.
    fn begin_job(self: &Rc<Self>, parsed: Parsed, args: String, reply: Option<Responder>) {
        let cold = {
            let st = self.st.borrow();
            let uncached = |info: &DisplayInfo| {
                !info.built_in && CapabilitiesCache::new(display_dir(&self.data_dir, &info.id, &info.edid_id)).load().is_none()
            };
            self.cli_targets(&parsed).unwrap_or_default().into_iter().any(|i| uncached(&st.displays[i].info))
        };
        let write = !matches!(parsed.command, CliCommand::Get(_));
        let seq = self.job_seq.get() + 1;
        self.job_seq.set(seq);
        *self.job.borrow_mut() = Some(Job { json: parsed.json, write, seq, reply, args });
        self.job_timer.start(slint::TimerMode::SingleShot, if cold { CLI_LIMIT_COLD } else { CLI_LIMIT }, || {
            with(|c| c.time_out())
        });
        self.pending_cli.borrow_mut().push(parsed);
        slint::Timer::single_shot(Duration::ZERO, || with(|c| c.flush_cli()));
    }

    /// Ends the command-line verb: prints its result here, or answers the launch that forwarded it.
    fn finish_job(&self, exit: i32, stdout: String, stderr: String) {
        self.job_timer.stop();
        self.pending_cli.borrow_mut().clear();
        *self.lines.borrow_mut() = (0, vec![]);
        let Some(job) = self.job.take() else { return };
        log::write(&format!("CLI {}: exit {exit}", job.args));
        match job.reply {
            Some(responder) => responder.reply(Reply { exit, stdout, stderr }),
            None => {
                print!("{stdout}");
                eprint!("{stderr}");
                self.exit_code.set(exit);
            }
        }
        if self.headless.get() {
            self.quit_after_osd();
        }
    }

    /// Ends the command-line verb with an error: on stderr, or `{"error":…}` on stdout with `--json`.
    fn fail(&self, text: &str, exit: i32) {
        let json = self.job.borrow().as_ref().is_some_and(|j| j.json);
        let Reply { stdout, stderr, .. } = failure(text, exit, json);
        self.finish_job(exit, stdout, stderr);
    }

    /// The verb ran out of time: a write answers like its own result (`"kind":"TimedOut"`), a read with an error.
    fn time_out(&self) {
        const TEXT: &str = "Timed out waiting for the display";
        let exit = tvc_cli::exit_code(None, true);
        let write_json = self.job.borrow().as_ref().is_some_and(|j| j.json && j.write);
        if !write_json {
            return self.fail(TEXT, exit);
        }
        let stdout = format!("{{\"ok\":false,\"kind\":\"TimedOut\",\"message\":{}}}\n", json_str(TEXT));
        self.finish_job(exit, stdout, String::new());
    }

    fn quit_if_headless(&self) {
        if self.headless.get() {
            let _ = slint::quit_event_loop();
        }
    }

    /// One display's result of a command-line verb. Prints or answers once every display has given its own.
    fn report(&self, line: Line) {
        let Some(json) = self.job.borrow().as_ref().map(|j| j.json) else { return };
        let mut done = {
            let mut lines = self.lines.borrow_mut();
            // A late answer from an earlier job: no display owes one yet, or this display already gave its own.
            if lines.0 == 0 || lines.1.iter().any(|l| l.display == line.display) {
                return;
            }
            lines.1.push(line);
            if lines.1.len() < lines.0 {
                return;
            }
            std::mem::take(&mut lines.1)
        };
        done.sort_by_key(|l| l.display);
        let several = done.len() > 1;
        let out = if json {
            let items: Vec<&str> = done.iter().map(|l| l.json.as_str()).collect();
            if several { format!("[{}]", items.join(",")) } else { items.concat() }
        } else {
            let st = self.st.borrow();
            let text = |l: &Line| if several { format!("{}: {}", st.displays[l.display].info.name, l.text.replace('\n', ", ")) } else { l.text.clone() };
            done.iter().map(text).collect::<Vec<_>>().join("\n")
        };
        let exit = tvc_cli::combined_exit_code(&done.iter().map(|l| l.exit).collect::<Vec<_>>());
        self.finish_job(exit, format!("{out}\n"), String::new());
    }

    /// `{"display":"HP E243",...}` when several displays answer, the bare fields otherwise.
    fn json_line(&self, display: usize, fields: String) -> String {
        if self.lines.borrow().0 > 1 {
            format!("{{\"display\":{},{fields}}}", json_str(&self.st.borrow().displays[display].info.name))
        } else {
            format!("{{{fields}}}")
        }
    }

    fn report_missing(&self, display: usize) {
        let (text, status) = {
            let st = self.st.borrow();
            (i18n::english(|| not_connected_text(&st, &[display])), st.displays[display].status)
        };
        let kind = if status == MonitorStatus::NotFound { ResultKind::NotFound } else { ResultKind::NotResponding };
        let json = self.json_line(display, format!("\"error\":{}", json_str(&text)));
        self.report(Line { display, text, json, exit: tvc_cli::exit_code(Some(kind), true) });
    }

    /// `--get`. A headless run prints what its connect just read; a forwarded one re-reads the codes first, since the
    /// open app's values can be old.
    fn get(&self, targets: Vec<usize>, target: GetTarget) {
        let (forwarded, seq) = self.job.borrow().as_ref().map_or((false, 0), |j| (j.reply.is_some(), j.seq));
        let live: Vec<usize> = targets.iter().copied().filter(|i| self.st.borrow().displays[*i].ready()).collect();
        if !forwarded || live.is_empty() {
            return self.answer_get(targets, target);
        }
        let codes = [(GetTarget::Brightness, BRIGHTNESS), (GetTarget::Contrast, CONTRAST), (GetTarget::Input, INPUT),
            (GetTarget::ColourMode, COLOUR_MODE)];
        let flushed: Vec<_> = live.into_iter().map(|i| {
            let wanted = {
                let d = &self.st.borrow().displays[i];
                let wants = |(t, c): &&(GetTarget, u8)| (target == GetTarget::All || target == *t) && d.def(*c).is_some();
                codes.iter().filter(wants).map(|(_, c)| *c).collect()
            };
            self.send(i, Command::Refresh(wanted));
            let (tx, rx) = std::sync::mpsc::channel();
            self.send(i, Command::Flush(tx));
            rx
        }).collect();
        std::thread::spawn(move || {
            for rx in flushed {
                let _ = rx.recv_timeout(CLI_LIMIT);
            }
            let _ = slint::invoke_from_event_loop(move || {
                with(|c| {
                    if c.job.borrow().as_ref().is_some_and(|j| j.seq == seq) {
                        c.answer_get(targets, target);
                    }
                })
            });
        });
    }

    /// Prints or answers the values `--get` asked for. A forwarded run or link also shows them on the OSD.
    fn answer_get(&self, targets: Vec<usize>, target: GetTarget) {
        let mut shown = vec![];
        let screen = self.osd_screen(&targets);
        for i in targets {
            if !self.st.borrow().displays[i].ready() {
                self.report_missing(i);
                continue;
            }
            if self.st.borrow().displays[i].asleep {
                // Nothing is read then, so its values may be old.
                let text = format!("{} is asleep or this PC is locked", self.st.borrow().displays[i].info.name);
                let json = self.json_line(i, format!("\"error\":{}", json_str(&text)));
                shown.push(text.clone());
                self.report(Line { display: i, text, json, exit: tvc_cli::exit_code(Some(ResultKind::Asleep), true) });
                continue;
            }
            let fields = get_fields(&self.st.borrow().displays[i], target);
            let mut text = fields.iter().map(|(k, v, _)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n");
            let mut json = fields.iter().map(|(k, _, j)| format!("\"{k}\":{j}")).collect::<Vec<_>>().join(",");
            if fields.is_empty() {
                text = format!("{} doesn't have this setting", self.st.borrow().displays[i].info.name);
                json = format!("\"error\":{}", json_str(&text));
            }
            let kind = if fields.is_empty() { ResultKind::Unsupported } else { ResultKind::Ok };
            shown.push(text.replace('\n', " · "));
            self.report(Line { display: i, text, json: self.json_line(i, json), exit: tvc_cli::exit_code(Some(kind), true) });
        }
        if !self.headless.get() {
            let msg = if shown.is_empty() { not_connected_text(&self.st.borrow(), &[]) } else { shown.join("\n") };
            OsdHost::show(&self.osd, Content::Message(&msg), screen);
        }
    }

    /// Args forwarded by a second launch, which waits for `responder`'s answer. One verb runs at a time, so two
    /// never talk to a monitor at once: another launch gets busy and tries again. A headless run answers busy to
    /// everything, a plain launch included: it quits once its verb is done, and the launch then starts the app.
    pub fn on_forwarded(self: &Rc<Self>, args: Vec<String>, responder: Responder) {
        let parsed = match tvc_cli::parse(&args) {
            Ok(parsed) => parsed,
            Err(e) => {
                log::write(&format!("CLI {}: exit {}", args.join(" "), tvc_cli::EXIT_USAGE));
                let stderr = format!("{}\n", tvc_cli::usage_error(&e));
                return responder.reply(Reply { exit: tvc_cli::EXIT_USAGE, stderr, ..Reply::default() });
            }
        };
        let busy = |responder: Responder| {
            log::write(&format!("CLI {}: busy", args.join(" ")));
            drop(responder);
        };
        match parsed.command {
            _ if self.headless.get() => busy(responder),
            CliCommand::Show => {
                if !parsed.startup || !self.background_mode() {
                    self.show_window();
                }
                responder.reply(Reply::default());
            }
            CliCommand::List => {
                log::write(&format!("CLI {}", args.join(" ")));
                let list = self.backend.list.clone();
                std::thread::spawn(move || responder.reply(list_output(list(), parsed.json)));
            }
            _ if self.job.borrow().is_some() => busy(responder),
            _ => self.begin_job(parsed, args.join(" "), Some(responder)),
        }
    }

    /// The displays a verb is for, or why that isn't clear: never a guess between two.
    fn cli_targets(&self, parsed: &Parsed) -> Result<Vec<usize>, String> {
        let st = self.st.borrow();
        let Some(name) = &parsed.display else { return Ok(st.shown_displays()) };
        let names = |list: &[usize]| list.iter().map(|i| st.displays[*i].info.name.as_str()).collect::<Vec<_>>().join(", ");
        match st.named(name) {
            found if found.len() > 1 && !name.eq_ignore_ascii_case(ALL_DISPLAYS) => {
                Err(format!("\"{name}\" fits several displays: {}. Use the whole name.", names(&found)))
            }
            found => Ok(found),
        }
    }

    /// Runs the verbs that were waiting; one whose displays are still connecting goes back in the queue.
    fn flush_cli(self: &Rc<Self>) {
        let waiting = self.pending_cli.take();
        for parsed in waiting {
            self.run_cli(parsed);
        }
    }

    fn run_cli(self: &Rc<Self>, parsed: Parsed) {
        if !self.st.borrow().scanned {
            self.pending_cli.borrow_mut().push(parsed);
            return;
        }
        let targets = match self.cli_targets(&parsed) {
            Ok(targets) if targets.is_empty() => {
                let text = match &parsed.display {
                    Some(name) if !name.eq_ignore_ascii_case(ALL_DISPLAYS) => format!("No display called \"{name}\" is connected"),
                    _ => i18n::english(|| not_connected_text(&self.st.borrow(), &[])),
                };
                return self.cli_error(&text, tvc_cli::exit_code(Some(ResultKind::NotFound), true));
            }
            Ok(targets) => targets,
            Err(text) => return self.cli_error(&text, tvc_cli::EXIT_USAGE),
        };
        if targets.iter().any(|i| self.st.borrow().displays[*i].status == MonitorStatus::Connecting) {
            self.pending_cli.borrow_mut().push(parsed);
            return;
        }
        let code = match parsed.command {
            CliCommand::Input(_) | CliCommand::Get(GetTarget::Input) => Some(INPUT),
            CliCommand::Step { code, .. } => Some(code),
            CliCommand::Get(GetTarget::Contrast) => Some(CONTRAST),
            CliCommand::Get(GetTarget::ColourMode) => Some(COLOUR_MODE),
            _ => None,
        };
        let targets = code.map_or(targets.clone(), |code| self.st.borrow().having(targets, code));
        *self.lines.borrow_mut() = (targets.len(), vec![]);
        match parsed.command {
            CliCommand::Preset { night } => self.apply_preset(targets, night, Origin::Cli),
            CliCommand::Input(None) => self.switch_to_me(targets, Origin::Cli),
            CliCommand::Input(Some(code)) => {
                // The verb names a connector; each display has its own code for it.
                let kind = match code {
                    0x11 => "hdmi",
                    0x0F => "dp",
                    _ => "usbc",
                };
                self.switch_input(targets, kind, Origin::Cli);
            }
            CliCommand::Step { code, delta } => self.act(targets, Origin::Cli, |_, _| Ok(Command::Step { code, delta, origin: Origin::Cli })),
            CliCommand::Get(target) => self.get(targets, target),
            CliCommand::Show | CliCommand::Help | CliCommand::Version | CliCommand::List => self.finish_job(0, String::new(), String::new()),
        }
    }

    /// A verb that reached no display.
    fn cli_error(&self, text: &str, exit: i32) {
        OsdHost::show(&self.osd, Content::Message(text), self.osd_screen(&[]));
        self.fail(text, exit);
    }

    fn quit(&self) {
        let _ = slint::quit_event_loop();
    }

    // ---------------------------------------------------------------------------------------------------------
    // Shortcuts, tray and command line

    /// `code`: the control the action needs; displays without it are left out.
    fn shortcut_targets(&self, code: Option<u8>) -> Vec<usize> {
        let st = self.st.borrow();
        let pointer = (st.settings.shortcut_target == Target::Pointer).then(tvc_ddc::path_at_pointer).flatten();
        let targets = st.targets(st.settings.shortcut_target, pointer.as_deref());
        match code {
            Some(code) => st.having(targets, code),
            None => targets,
        }
    }

    /// Sends each target its command, or says on screen why nothing happened.
    fn act(&self, targets: Vec<usize>, origin: Origin, make: impl Fn(&State, &Display) -> Result<Command, String>) {
        let mut sent = vec![];
        let mut refused = vec![];
        for i in &targets {
            let command = {
                let st = self.st.borrow();
                let d = &st.displays[*i];
                // A command-line verb's refusal is its answer, so English.
                d.ready().then(|| if origin == Origin::Cli { i18n::english(|| make(&st, d)) } else { make(&st, d) })
            };
            match command {
                Some(Ok(command)) => sent.push((*i, command)),
                Some(Err(why)) => refused.push((*i, why)),
                None if origin == Origin::Cli => self.report_missing(*i),
                None => {} // a shortcut's miss must not answer a command-line verb that is running
            }
        }
        if sent.is_empty() {
            let text = refused.first().map_or_else(|| not_connected_text(&self.st.borrow(), &targets), |(_, why)| why.clone());
            OsdHost::show(&self.osd, Content::Message(&text), self.osd_screen(&targets));
        }
        *self.asked.borrow_mut() = (sent.iter().map(|(i, _)| *i).collect(), false);
        for (display, text) in refused.into_iter().filter(|_| origin == Origin::Cli) {
            let kind = ResultKind::Unsupported;
            let json = self.json_line(display, format!("\"ok\":false,\"kind\":\"{kind:?}\",\"message\":{}", json_str(&text)));
            self.report(Line { display, text, json, exit: tvc_cli::exit_code(Some(kind), true) });
        }
        for (i, command) in sent {
            if origin == Origin::Cli {
                self.owed.borrow_mut().sent(i, self.job_seq.get());
            }
            self.send(i, command);
        }
    }

    fn apply_preset(&self, targets: Vec<usize>, night: bool, origin: Origin) {
        self.act(targets, origin, |st, d| {
            let saved = st.display_settings(d);
            Ok(Command::ApplyPreset { preset: if night { saved.night } else { saved.day }, origin })
        });
    }

    fn switch_to_me(&self, targets: Vec<usize>, origin: Origin) {
        platform::wake::nudge();
        self.act(targets, origin, |st, d| match st.this_pc(d) {
            // Shortcut, link or command line: asked for on purpose.
            Some(code) => Ok(Command::Set { code: INPUT, value: code.into(), confirmed: true, origin }),
            None if d.def(INPUT).is_none() => Err(trf("{0} has no input to switch", &[&d.shown_name()])),
            None => Err(trf("Choose this PC's input for {0} in Settings first", &[&d.shown_name()])),
        });
    }

    fn switch_input(&self, targets: Vec<usize>, kind: &str, origin: Origin) {
        platform::wake::nudge();
        self.act(targets, origin, |_, d| match view::inputs(d).into_iter().find(|i| i.kind == kind) {
            Some(i) => Ok(Command::Set { code: INPUT, value: i.code.into(), confirmed: true, origin }),
            None => {
                let name = match kind {
                    "hdmi" => "HDMI",
                    "dp" => "DisplayPort",
                    _ => "USB-C",
                };
                Err(trf("{0} has no {1} input", &[&d.shown_name(), &name]))
            }
        });
    }

    fn on_hotkey(self: &Rc<Self>, id: usize) {
        let Some(action) = Action::ALL.iter().copied().find(|a| a.id() as usize == id) else { return };
        if action == Action::OpenPanel {
            self.show_window();
            return;
        }
        let targets = match action {
            Action::ContrastUp | Action::ContrastDown => self.shortcut_targets(Some(CONTRAST)),
            Action::InputHdmi | Action::InputDp | Action::InputUsbC | Action::SwitchToMe => self.shortcut_targets(Some(INPUT)),
            _ => self.shortcut_targets(None),
        };
        let origin = Origin::Hotkey;
        let step = |code, delta| self.act(targets.clone(), origin, |_, _| Ok(Command::Step { code, delta, origin }));
        match action {
            Action::BrightnessUp => step(BRIGHTNESS, HOTKEY_STEP),
            Action::BrightnessDown => step(BRIGHTNESS, -HOTKEY_STEP),
            Action::ContrastUp => step(CONTRAST, HOTKEY_STEP),
            Action::ContrastDown => step(CONTRAST, -HOTKEY_STEP),
            Action::DayPreset | Action::NightPreset => self.apply_preset(targets, action == Action::NightPreset, origin),
            Action::InputHdmi => self.switch_input(targets, "hdmi", origin),
            Action::InputDp => self.switch_input(targets, "dp", origin),
            Action::InputUsbC => self.switch_input(targets, "usbc", origin),
            Action::SwitchToMe => self.switch_to_me(targets, origin),
            Action::OpenPanel => {}
        }
    }

    // ---------------------------------------------------------------------------------------------------------
    // Settings → tray, hotkeys, autostart (re-applied after every save, as 0.0.4)

    fn apply_settings(self: &Rc<Self>) {
        self.arm_auto();
        self.arm_follow();
        let (background, start) = {
            let st = self.st.borrow();
            (st.settings.background_mode, st.settings.start_with_windows)
        };
        if !self.demo {
            if let Err(e) = platform::autostart::apply(start) {
                log::write(&format!("Autostart: {e}"));
            }
        }
        if background {
            self.ensure_tray();
        } else {
            self.tray.borrow_mut().take();
        }
        self.register_hotkeys();
    }

    /// Starts listening to the laptop screen's brightness and keyboards' keys the first time the setting is on.
    fn arm_follow(&self) {
        if !self.st.borrow().settings.follow_laptop || self.laptop.watching.replace(true) {
            return;
        }
        tvc_ddc::watch_built_in(|level| {
            let _ = slint::invoke_from_event_loop(move || with(|c| c.on_laptop_level(level.into())));
        });
        platform::brightness_keys::listen(|key| {
            let _ = slint::invoke_from_event_loop(move || with(|c| c.on_brightness_key(key)));
        });
    }

    /// A keyboard's brightness key went down (`Some(true)` = brighter) or up. Holding it repeats.
    fn on_brightness_key(&self, key: platform::brightness_keys::Key) {
        self.key_repeat.stop();
        let Some(up) = key.filter(|_| self.st.borrow().settings.follow_laptop) else { return };
        log::write(if up { "Brightness key: up" } else { "Brightness key: down" });
        self.step_by_key(up);
        // From one end to the other at most, in case the keyboard is unplugged while the key is down.
        let left = Cell::new(100 / BRIGHTNESS_KEY_STEP);
        self.key_repeat.start(slint::TimerMode::Repeated, KEY_REPEAT, move || {
            let more = left.replace(left.get() - 1) > 0;
            with(|c| if more { c.step_by_key(up) } else { c.key_repeat.stop() });
        });
    }

    fn step_by_key(&self, up: bool) {
        let targets = self.st.borrow().key_targets();
        if targets.is_empty() {
            return;
        }
        let (code, origin) = (BRIGHTNESS, Origin::Hotkey);
        let delta = if up { BRIGHTNESS_KEY_STEP } else { -BRIGHTNESS_KEY_STEP };
        self.act(targets, origin, |_, _| Ok(Command::Step { code, delta, origin }));
    }

    /// The laptop's brightness keys (or Windows) changed its screen: move the monitors by as much.
    fn on_laptop_level(&self, now: i32) {
        let moved = {
            let mut st = self.st.borrow_mut();
            let shown = st.present().into_iter().map(|i| &st.displays[i]).find(|d| d.info.built_in).and_then(|d| d.percent(BRIGHTNESS));
            let before = self.laptop.level.replace(Some(now)).or(shown);
            let ours = self.laptop.ours.get().is_some_and(|at| at.elapsed() < OWN_CHANGE);
            let Some(before) = before.filter(|b| *b != now && !ours && st.settings.follow_laptop) else { return };
            let moved = st.follow_laptop(before, now);
            for (i, value) in &moved {
                st.displays[*i].dragged.insert(BRIGHTNESS, *value);
            }
            moved
        };
        for (i, value) in moved {
            self.send(i, Command::DragTo { code: BRIGHTNESS, value });
            self.finish_drag(i as i32, BRIGHTNESS); // a held key is one change
        }
        self.render();
    }

    fn ensure_tray(self: &Rc<Self>) {
        if self.tray.borrow().is_some() {
            return;
        }
        #[cfg(target_os = "linux")]
        {
            if !self.tray_host_ready() {
                return;
            }
            // The panel's light or dark scheme picks the glyph.
            platform::taskbar::watch(|| {
                let _ = slint::invoke_from_event_loop(|| with(|c| c.update_tray()));
            });
        }
        let Ok(tray) = Tray::new() else {
            log::write("Tray: could not create the icon");
            return;
        };
        crate::select_ui_language();
        tray.set_brightness_items(cfg!(target_os = "linux"));
        tray.on_open(|| with(|c| c.show_window()));
        tray.on_preset(|i| with(|c| c.apply_preset(c.shortcut_targets(None), i == 1, Origin::Tray)));
        tray.on_switch_to_me(|| with(|c| c.switch_to_me(c.shortcut_targets(Some(INPUT)), Origin::Tray)));
        tray.on_step_brightness(|delta| {
            with(|c| {
                let origin = Origin::Tray;
                c.act(c.shortcut_targets(None), origin, |_, _| Ok(Command::Step { code: BRIGHTNESS, delta, origin }));
            })
        });
        #[cfg(windows)]
        tray.on_update_restart(|| with(|c| c.updater(|u| u.restart())));
        tray.on_quit(|| with(|c| c.quit()));
        *self.tray.borrow_mut() = Some(tray);
        self.update_tray();
    }

    /// Whether to create the tray now. ksni gives up for good when no StatusNotifier host is on the session bus, so a
    /// tray made at login before the panel is up would never appear. Without a host this looks every 2 s and creates
    /// the tray once one appears; after 60 s it opens the window, so the app never runs unseen. True also when the bus
    /// can't be asked.
    #[cfg(target_os = "linux")]
    fn tray_host_ready(self: &Rc<Self>) -> bool {
        if platform::dbus::tray_host_present() != Some(false) {
            self.tray_wait.stop();
            return true;
        }
        if !self.tray_wait.running() {
            log::write("Tray: no tray host on the session bus yet; waiting for one");
            let mut waited = 0u32;
            self.tray_wait.start(slint::TimerMode::Repeated, Duration::from_secs(2), move || {
                waited += 2;
                with(|c| {
                    if !c.background_mode() || c.tray.borrow().is_some() {
                        c.tray_wait.stop();
                    } else if platform::dbus::tray_host_present() != Some(false) {
                        c.tray_wait.stop();
                        c.ensure_tray();
                    } else if waited == 60 && c.window.borrow().is_none() {
                        log::write("Tray: still no tray host after 60 s; opening the window");
                        c.show_window();
                    }
                })
            });
        }
        false
    }

    fn update_tray(&self) {
        let tray = self.tray.borrow();
        let Some(tray) = tray.as_ref() else { return };
        let st = self.st.borrow();
        let displays: Vec<&Display> = st.present().into_iter().map(|i| &st.displays[i]).collect();
        // The laptop screen always answers; it must not hide a monitor that doesn't.
        let external = displays.iter().any(|d| !d.info.built_in);
        let status = |s: MonitorStatus| displays.iter().any(|d| d.status == s && !(external && d.info.built_in));
        let status = if displays.is_empty() {
            if st.scanned { MonitorStatus::NotFound } else { MonitorStatus::Connecting }
        } else {
            [MonitorStatus::Connected, MonitorStatus::NotResponding, MonitorStatus::Connecting]
                .into_iter()
                .find(|s| status(*s))
                .unwrap_or(MonitorStatus::NotFound)
        };
        let ready: Vec<String> = displays.iter().filter(|d| d.ready()).map(|d| d.shown_name()).collect();
        let n = ready.len();
        let name = if let [only] = &ready[..] { only.clone() } else { trn("{0} display", "{0} displays", n as u64, &[&n]) };
        tray.set_connected(!ready.is_empty());
        tray.set_tip(crate::tray::tooltip(status, &name).into());
        tray.set_image(crate::tray::icon(tray, status, platform::taskbar::is_light()));
        #[cfg(windows)]
        if let Some(view) = self.update.borrow().as_ref() {
            crate::updates::show_in_tray(view, tray);
        }
    }

    /// Registers the shortcuts while Run in background is on; suspends them otherwise.
    fn register_hotkeys(self: &Rc<Self>) {
        if !self.background_mode() {
            if let Some(h) = self.hotkeys.borrow_mut().as_mut() {
                h.suspend();
            }
            return;
        }
        if self.hotkeys.borrow().is_none() {
            let created = platform::hotkeys::Hotkeys::new(|id| {
                let _ = slint::invoke_from_event_loop(move || with(|c| c.on_hotkey(id)));
            });
            self.st.borrow_mut().hotkeys_available = created.is_some();
            *self.hotkeys.borrow_mut() = created;
        }
        let map: Vec<(usize, platform::hotkeys::Gesture)> = {
            let st = self.st.borrow();
            Action::ALL
                .iter()
                .filter_map(|a| {
                    let g = Gesture::parse(st.settings.hotkeys.get(a)?)?;
                    Some((a.id() as usize, platform::hotkeys::Gesture { mods: g.mods, vk: g.vk }))
                })
                .collect()
        };
        let failed = match self.hotkeys.borrow_mut().as_mut() {
            Some(h) => h.register(&map),
            None => return,
        };
        self.st.borrow_mut().failed_hotkeys =
            Action::ALL.iter().copied().filter(|a| failed.contains(&(a.id() as usize))).collect();
    }

    // ---------------------------------------------------------------------------------------------------------
    // Engine events

    pub fn on_event(self: &Rc<Self>, i: usize, event: Event) {
        match event {
            Event::Status { status, failure } => self.on_status(i, status, failure),
            Event::Controls(rc) => {
                let mut st = self.st.borrow_mut();
                st.displays[i].controls = rc;
                st.displays[i].reading_caps = false;
                drop(st);
                self.render();
            }
            Event::Value { code, reading } => {
                self.st.borrow_mut().displays[i].set_value(code, reading);
                self.render();
            }
            Event::Result { origin, code, preset, result } => self.on_result(i, origin, code, preset, result),
            Event::NotSaved(why) => self.show_toast(&trf("Couldn't save: {0}", &[&why])),
            Event::Finder(f) => {
                if self.st.borrow().finder_display == Some(i) {
                    self.on_finder(f);
                }
            }
            Event::Asleep(asleep) => {
                self.st.borrow_mut().displays[i].asleep = asleep;
                if !asleep {
                    self.auto_tick(); // catch up on a Day/Night change missed while asleep
                }
                self.update_tray();
                self.render();
            }
            Event::SafeMode(on) => {
                self.st.borrow_mut().displays[i].safe_mode = on;
                self.render();
            }
        }
    }

    fn on_status(self: &Rc<Self>, i: usize, status: MonitorStatus, failure: Option<LinkFailure>) {
        let connected = status == MonitorStatus::Connected;
        let read_caps = {
            let mut st = self.st.borrow_mut();
            let d = &mut st.displays[i];
            if d.status != status {
                d.retrying = false;
                d.retried = false;
            }
            if !connected {
                d.reading_caps = false;
            }
            d.status = status;
            d.failure = failure;
            if connected {
                d.shown_status = Some((status, None));
            } else {
                d.dragged.clear();
                d.caps_requested = false; // asked again on the next connect; the engine ignores it after a live read
            }
            connected && !self.headless.get() && !std::mem::replace(&mut d.caps_requested, true)
        };
        if connected {
            self.keep_first_values(i);
        } else {
            self.arm_banner_hold();
        }
        if read_caps {
            // Connected on the cached capabilities; refresh them from the monitor once things are quiet.
            slint::Timer::single_shot(Duration::from_secs(2), move || with(|c| c.read_capabilities(i)));
        }
        if status != MonitorStatus::Connecting {
            self.flush_cli();
        }
        if connected {
            self.auto_tick();
        }
        if self.window.borrow().is_some() {
            self.refresh_setup_hints();
        }
        self.update_tray();
        self.render();
    }

    /// Gives a display seen for the first time its Day and Night values, from how it looks now.
    fn keep_first_values(&self, i: usize) {
        let first = {
            let st = self.st.borrow();
            let d = &st.displays[i];
            let brightness = d.reading(BRIGHTNESS);
            if self.read_only.get() || brightness.is_none() {
                return;
            }
            st.settings.first_values(&d.info.id, &d.info.edid_id, brightness, d.reading(CONTRAST))
        };
        if let Some(first) = first {
            self.st.borrow_mut().edit_display_settings(i, |saved| *saved = first);
            self.save_file();
        }
    }

    /// Asks display `i` for a live capability read; the window shows progress until its `Controls` event, or until the
    /// engine has handled the command (it sends none when it skips the read, the read fails or nothing changed).
    fn read_capabilities(&self, i: usize) {
        if !self.st.borrow().displays[i].ready() {
            return; // lost in the meantime: the next connect asks again
        }
        self.st.borrow_mut().displays[i].reading_caps = true;
        self.send(i, Command::ReadCapabilities);
        let (tx, rx) = std::sync::mpsc::channel();
        self.send(i, Command::Flush(tx));
        std::thread::spawn(move || {
            let _ = rx.recv();
            let _ = slint::invoke_from_event_loop(move || {
                with(|c| {
                    c.st.borrow_mut().displays[i].reading_caps = false;
                    c.render();
                })
            });
        });
        self.render();
    }

    fn arm_banner_hold(&self) {
        self.banner_hold.start(slint::TimerMode::SingleShot, BANNER_HOLD, || {
            with(|c| {
                for d in &mut c.st.borrow_mut().displays {
                    d.shown_status = Some((d.status, d.failure));
                }
                c.render();
            })
        });
    }

    fn on_result(self: &Rc<Self>, i: usize, origin: Origin, code: Option<u8>, preset: Option<String>, result: WriteResult) {
        let name = {
            let mut st = self.st.borrow_mut();
            let d = &mut st.displays[i];
            if let Some(code) = code {
                d.dragged.remove(&code);
            }
            d.info.name.clone()
        };
        log::write(&result_line(&name, origin, &result));
        match origin {
            Origin::Window => self.result_in_window(i, code, preset, &result),
            // automatic presets stay quiet; only a failure is worth a word, and only in an open window.
            Origin::Schedule => {
                if result.outcome != WriteOutcome::Ok {
                    // Not reached: try again on the next tick. A value the display refused would be refused every minute.
                    if result.outcome == WriteOutcome::NotResponding || result.kind == ResultKind::Asleep {
                        self.st.borrow_mut().displays[i].auto_phase = None;
                    }
                    self.show_toast(&trf("Automatic Day/Night: {0}", &[&self.named(i, &result.message)]));
                } else if self.st.borrow_mut().remember_phase(i) {
                    self.save_file();
                }
            }
            _ => {
                self.osd_result(i, code, &result);
                if origin == Origin::Cli && self.owed.borrow_mut().answered(i) == Some(self.job_seq.get()) {
                    let fields = format!(
                        "\"ok\":{},\"kind\":{},\"message\":{}",
                        result.outcome == WriteOutcome::Ok,
                        json_str(&format!("{:?}", result.kind)),
                        json_str(&result.message)
                    );
                    let exit = tvc_cli::exit_code(Some(result.kind), true);
                    self.report(Line { display: i, text: result.message.clone(), json: self.json_line(i, fields), exit });
                }
            }
        }
    }

    /// Says which display a message is about, when there are several.
    fn named(&self, i: usize, message: &str) -> String {
        let st = self.st.borrow();
        if st.present().len() > 1 { format!("{}: {message}", st.displays[i].shown_name()) } else { message.to_string() }
    }

    fn result_in_window(self: &Rc<Self>, i: usize, code: Option<u8>, preset: Option<String>, result: &WriteResult) {
        let ok = result.outcome == WriteOutcome::Ok;
        let silent = result.outcome == WriteOutcome::NotResponding;
        let mut toast = false;
        let mut message = result.message.clone();
        {
            let mut st = self.st.borrow_mut();
            let d = &mut st.displays[i];
            match code {
                Some(c @ (BRIGHTNESS | CONTRAST)) => {
                    match (result.outcome, result.kept) {
                        (WriteOutcome::Ok, _) => drop(d.notes.remove(&c)),
                        (WriteOutcome::Blocked, Some(kept)) => {
                            let note = match (c == BRIGHTNESS, d.info.built_in) {
                                (true, true) => trf("Your laptop kept brightness at {0}", &[&kept]),
                                (true, false) => trf("Your monitor kept brightness at {0}", &[&kept]),
                                (false, _) => trf("Your monitor kept contrast at {0}", &[&kept]),
                            };
                            let lock = if c == BRIGHTNESS { tr(&d.profile.brightness_lock_note) } else { String::new() };
                            let note = format!("{note}{lock}");
                            d.notes.insert(c, note);
                        }
                        (WriteOutcome::NotResponding, _) => {}
                        _ => drop(d.notes.insert(c, result.message.clone())),
                    }
                    if !ok {
                        d.bump(c); // snap the slider back to the monitor's value
                    }
                }
                Some(c) => {
                    if ok {
                        d.notes.remove(&c);
                        if let Some(name) = d.def(c).filter(|def| def.kind == ControlKind::Action).map(ControlDefinition::shown_name) {
                            let dir = display_dir(&self.data_dir, &d.info.id, &d.info.edid_id);
                            d.backup = BackupStore::new(dir).latest_time();
                            toast = true;
                            message = trf("{0} done. You can undo it with Restore backup.", &[&name]);
                            // A reset changes many values: re-read every non-action card.
                            let defs = d.controls.controls.values();
                            let codes = defs.filter(|d| d.kind != ControlKind::Action && d.section != Section::Hidden).map(|d| d.code);
                            self.send(i, Command::Refresh(codes.collect()));
                        }
                    } else if !silent {
                        toast = view::GAINS.contains(&c) || c == INPUT || c == COLOUR_MODE;
                        d.notes.insert(c, result.message.clone());
                    }
                    d.bump(c);
                }
                None if preset.is_some() => toast = !ok && !silent,
                None => toast = true, // Restore backup
            }
        }
        if toast {
            self.show_toast(&self.named(i, &message));
        }
        self.render();
    }

    /// Shows a shortcut's result. Several displays share one OSD: their average, or the first refusal.
    fn osd_result(&self, i: usize, code: Option<u8>, result: &WriteResult) {
        let (asked, refused) = self.asked.borrow().clone();
        let several = asked.len() > 1 && asked.contains(&i);
        let ok = result.outcome == WriteOutcome::Ok;
        if several && ok && refused {
            return;
        }
        if !ok {
            self.asked.borrow_mut().1 = true;
        }
        let screen = self.osd_screen(if several { &asked } else { std::slice::from_ref(&i) });
        let st = self.st.borrow();
        let d = &st.displays[i];
        if result.outcome == WriteOutcome::NotResponding && !d.ready() {
            let msg = not_connected_text(&st, &[i]);
            drop(st);
            OsdHost::show(&self.osd, Content::Message(&msg), screen);
            return;
        }
        let who = match st.present().len() {
            _ if several => if asked.len() == st.present().len() { tr("all displays") } else { trf("{0} displays", &[&asked.len()]) },
            0 | 1 => String::new(),
            _ => d.shown_name(),
        };
        if let (Some(c @ (BRIGHTNESS | CONTRAST)), true, Some(value)) = (code, ok, result.value) {
            let (glyph, label) = if c == BRIGHTNESS { (glyph::SUN, tr("Brightness")) } else { (glyph::CONTRAST, tr("Contrast")) };
            let label = if who.is_empty() { label } else { format!("{label} · {who}") };
            let (value, max) = if several {
                let levels: Vec<i32> = asked.iter().filter_map(|i| st.displays[*i].percent(c)).collect();
                ((levels.iter().sum::<i32>() / levels.len().max(1) as i32) as u16, 100)
            } else {
                (value, d.reading(c).map_or(100, |r| r.max))
            };
            drop(st);
            OsdHost::show(&self.osd, Content::Level { glyph, label: &label, value, max }, screen);
            return;
        }
        let msg = match (several && ok, who.is_empty()) {
            // each display has its own input or value here, so say what was asked for
            (true, _) if code == Some(INPUT) => trf("Input switched on {0}", &[&who]),
            (_, true) => result.message.clone(),
            (true, _) => format!("{} · {who}", result.message),
            _ => format!("{}: {}", d.shown_name(), result.message),
        };
        drop(st);
        OsdHost::show(&self.osd, Content::Message(&msg), screen);
    }

    /// Where the OSD goes: the screen of the one display it is about, else the screen under the pointer.
    fn osd_screen(&self, displays: &[usize]) -> Option<Rect> {
        let path = match displays {
            [i] => Some(self.st.borrow().displays[*i].info.path.clone()),
            _ => None,
        };
        tvc_ddc::work_area(path.as_deref())
    }

    fn quit_after_osd(&self) {
        // The OSD stays 1.2 s after its last update; exit once it has faded. `--get` shows none.
        let get = matches!(self.osd.try_borrow().map(|o| o.is_shown()), Ok(false));
        let wait = if get { Duration::ZERO } else { Duration::from_millis(1500) };
        slint::Timer::single_shot(wait, || with(|c| c.quit_if_headless()));
    }

    fn refresh_setup_hints(&self) {
        let mut st = self.st.borrow_mut();
        let failure = st.present().into_iter().map(|i| &st.displays[i]).filter(|d| !d.ready() && !d.info.built_in).find_map(|d| d.failure);
        let backlight_denied = st
            .present()
            .into_iter()
            .map(|i| &st.displays[i])
            .any(|d| !d.ready() && d.info.built_in && d.failure == Some(LinkFailure::PermissionDenied));
        let hints = platform::setup::hints(failure, backlight_denied, st.hotkeys_available);
        st.setup_runs.retain(|id, run| run.running || run.checking || hints.iter().any(|h| h.id == *id));
        st.setup_hints = hints;
    }

    /// A setup card's button: runs its fix on a worker thread (Linux asks for the password through polkit).
    fn run_setup_fix(self: &Rc<Self>, id: &str) {
        let (id, fix) = {
            let mut st = self.st.borrow_mut();
            let Some((id, fix)) = st.setup_hints.iter().find(|h| h.id == id).and_then(|h| Some((h.id, h.fix.clone()?)))
            else {
                return;
            };
            let run = st.setup_runs.entry(id).or_default();
            if run.running || run.checking {
                return;
            }
            *run = SetupRun { running: true, result: tr("Working…"), ..SetupRun::default() };
            (id, fix)
        };
        self.render();
        let still = fix.still.clone();
        let spawned = std::thread::Builder::new().name("tvc-setup-fix".into()).spawn(move || {
            let outcome = platform::privileged::run(&fix);
            let _ = slint::invoke_from_event_loop(move || with(|c| c.setup_fix_done(id, &fix.still, &outcome)));
        });
        if let Err(e) = spawned {
            self.setup_fix_done(id, &still, &platform::privileged::Outcome::Failed(e.to_string()));
        }
    }

    /// A fix ended. After a successful one: look again (facts, displays, the links) and say what's left.
    fn setup_fix_done(self: &Rc<Self>, id: &'static str, still: &str, outcome: &platform::privileged::Outcome) {
        use platform::privileged::Outcome;
        log::write(&format!("Setup fix {id}: {outcome:?}"));
        let run = match outcome.text(still) {
            Some(result) => SetupRun { result, ..SetupRun::default() },
            None => SetupRun { checking: true, result: tr("Checking…"), ..SetupRun::default() },
        };
        self.st.borrow_mut().setup_runs.insert(id, run);
        if matches!(outcome, Outcome::Done | Outcome::AfterLogin) {
            platform::setup::recheck();
            self.scan_unless_asleep();
            self.send_all(Command::RequestReconnect);
            slint::Timer::single_shot(SETUP_CHECK_AFTER, move || with(|c| c.setup_check_done(id)));
        }
        self.render();
    }

    /// The check after a fix: its card gone means fixed; still there, it says what's left to do.
    fn setup_check_done(&self, id: &'static str) {
        self.refresh_setup_hints();
        let fixed = {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            let still = st.setup_hints.iter().find(|h| h.id == id).map(|h| h.fix.as_ref().map_or(String::new(), |f| f.still.clone()));
            match (still, st.setup_runs.get_mut(id)) {
                (Some(still), Some(run)) if run.checking => {
                    *run = SetupRun { result: still, ..SetupRun::default() };
                    false
                }
                (None, Some(run)) if run.checking => {
                    st.setup_runs.remove(id);
                    true
                }
                _ => false,
            }
        };
        if fixed {
            self.show_toast(&tr("Setup done"));
        }
        self.render();
    }

    // ---------------------------------------------------------------------------------------------------------
    // Window

    pub fn show_window(self: &Rc<Self>) {
        if self.headless.get() {
            self.start_resident(false);
        }
        #[cfg(target_os = "linux")]
        let created = self.window.borrow().is_none();
        if self.window.borrow().is_none() {
            let Ok(ui) = MainWindow::new() else {
                log::write("Could not create the main window");
                return;
            };
            ui.set_forced_scheme(self.scheme);
            crate::select_ui_language();
            wire(&ui);
            ui.window().on_close_requested(|| {
                with(|c| c.on_window_closed());
                slint::CloseRequestResponse::HideWindow
            });
            *self.window.borrow_mut() = Some(ui);
        }
        self.refresh_setup_hints();
        self.render();
        // The Linux facts behind the cards are looked up on a worker thread: show them once they're in.
        #[cfg(target_os = "linux")]
        slint::Timer::single_shot(Duration::from_millis(1500), || {
            with(|c| {
                if c.window.borrow().is_some() {
                    c.refresh_setup_hints();
                    c.render();
                }
            })
        });
        if let Some(ui) = self.window.borrow().as_ref() {
            let _ = ui.show();
            ui.window().set_minimized(false);
            ui.window().with_winit_window(|w| w.focus_window());
            #[cfg(target_os = "linux")]
            if !created {
                raise_on_wayland(ui);
            }
        }
        platform::efficiency::set_window_visible(true);
        self.send_all(Command::KeepTrying(true));
        self.refresh_shown();
        self.scan_unless_asleep();
        self.poll.start(slint::TimerMode::Repeated, POLL_EVERY, || {
            with(|c| {
                if !c.minimized() {
                    let st = c.st.borrow();
                    st.shown_displays().into_iter().for_each(|i| c.send(i, Command::Poll(st.displays[i].display_codes())));
                }
            })
        });
        self.scan_timer.start(slint::TimerMode::Repeated, SCAN_EVERY, || {
            with(|c| {
                if !c.minimized() {
                    c.scan_unless_asleep();
                }
            })
        });
    }

    fn minimized(&self) -> bool {
        self.window.borrow().as_ref().is_some_and(|w| w.window().is_minimized())
    }

    fn on_window_closed(self: &Rc<Self>) {
        self.poll.stop();
        self.scan_timer.stop();
        self.send_all(Command::KeepTrying(false));
        self.confirm.borrow_mut().take();
        self.dialogs.borrow_mut().clear();
        if self.editor.borrow_mut().take().is_some() {
            self.register_hotkeys();
        }
        platform::efficiency::set_window_visible(false);
        if !self.background_mode() {
            self.quit();
            return;
        }
        // No tray and no host to make one: a hidden window would leave the app running unseen.
        #[cfg(target_os = "linux")]
        if self.tray.borrow().is_none() && platform::dbus::tray_host_present() == Some(false) {
            log::write("Tray: no tray host on this desktop, so closing the window exits");
            self.quit();
            return;
        }
        // Detach it now so nothing renders into the hidden window; drop the component on the next loop turn,
        // not inside its own callback.
        let window = self.window.borrow_mut().take();
        slint::Timer::single_shot(Duration::ZERO, move || drop(window));
    }

    fn visible_window(&self) -> Option<std::cell::Ref<'_, MainWindow>> {
        std::cell::Ref::filter_map(self.window.borrow(), |w| w.as_ref().filter(|w| w.window().is_visible())).ok()
    }

    /// Pushes state into the window. It exists only from just before its show until it is closed, so this never
    /// touches a hidden window.
    fn render(&self) {
        let window = self.window.borrow();
        let Some(ui) = window.as_ref() else { return };
        let st = self.st.borrow();
        view::render(&ui.global::<App>(), &st);
        #[cfg(windows)]
        if let Some(view) = self.update.borrow().as_ref() {
            crate::updates::show(view, &ui.global::<App>());
        }
    }

    /// The updater has something new to show.
    #[cfg(windows)]
    pub fn on_update(&self, view: updater::View) {
        *self.update.borrow_mut() = Some(view);
        self.update_tray();
        self.render();
    }

    #[cfg(windows)]
    fn updater(&self, f: impl FnOnce(&updater::Updater)) {
        if let Some(updater) = self.updater.borrow().as_ref() {
            f(updater);
        }
    }

    fn show_toast(&self, text: &str) {
        let Some(ui) = self.visible_window() else { return };
        ui.global::<App>().set_toast(text.into());
        drop(ui);
        self.toast.start(slint::TimerMode::SingleShot, TOAST_FOR, || {
            with(|c| {
                if let Some(ui) = c.visible_window() {
                    ui.global::<App>().set_toast(SharedString::new());
                }
            })
        });
    }

    /// Shows a confirm; while another is open it waits its turn. Without a visible window it is dropped (Cancel).
    fn ask(&self, dialog: Dialog, on_yes: Pending) {
        let Some(ui) = self.visible_window() else { return };
        let app = ui.global::<App>();
        if app.get_dialog().visible {
            self.dialogs.borrow_mut().push_back((dialog, on_yes));
            return;
        }
        app.set_dialog(Dialog { visible: true, ..dialog });
        *self.confirm.borrow_mut() = Some(on_yes);
    }

    fn on_dialog_result(self: &Rc<Self>, yes: bool) {
        if let Some(ui) = self.visible_window() {
            ui.global::<App>().set_dialog(Dialog::default());
        }
        let pending = self.confirm.borrow_mut().take();
        if let (true, Some(f)) = (yes, pending) {
            f(self);
        } else {
            // Cancelled: snap every control back to the monitor's values.
            self.st.borrow_mut().displays.iter_mut().for_each(Display::bump_all);
            self.render();
        }
        // On the next turn, so the overlay is rebuilt and its Cancel takes focus again.
        let next = self.dialogs.borrow_mut().pop_front();
        if let Some((dialog, on_yes)) = next {
            slint::Timer::single_shot(Duration::ZERO, move || with(|c| c.ask(dialog, on_yes)));
        }
    }

    // ---------------------------------------------------------------------------------------------------------
    // Window actions. `display` is a display's index, or `view::EVERY` for the displays shown.

    fn toggle_expand(&self, key: &str) {
        {
            let mut st = self.st.borrow_mut();
            if !st.expanded.remove(key) {
                st.expanded.insert(key.to_string());
            }
        }
        self.render();
    }

    fn select_input(self: &Rc<Self>, i: usize, code: u16) {
        let st = self.st.borrow();
        let Some(d) = st.displays.get(i).filter(|d| d.ready() && d.value(INPUT) != Some(code)) else { return };
        let set = move |c: &Rc<Controller>| {
            platform::wake::nudge();
            // Confirmed by the dialog below, or this PC's own input.
            c.send(i, Command::Set { code: INPUT, value: code, confirmed: true, origin: Origin::Window });
        };
        if st.this_pc(d).map(u16::from) == Some(code) {
            drop(st);
            set(self);
            return;
        }
        let input = view::inputs(d).into_iter().find(|i| u16::from(i.code) == code);
        let label = input.map_or_else(|| view::input_label(d, code), |i| i.shown_label());
        let label = if st.present().len() > 1 { trf("{0} on {1}", &[&label, &d.shown_name()]) } else { label };
        let def = d.def(INPUT);
        let title = def.and_then(|d| d.confirm_title.as_deref()).map_or_else(|| trf("Switch to {0}?", &[&label]), |t| tr(t).replace("{label}", &label));
        let body = def.and_then(|d| d.confirm_body.as_deref()).map(tr).unwrap_or_default();
        let button = def.and_then(|d| d.confirm_button.as_deref()).map_or_else(|| tr("Switch"), tr);
        drop(st);
        self.ask(
            Dialog { title: title.into(), message: body.into(), primary: button.into(), secondary: tr("Cancel").into(), visible: true },
            Box::new(set),
        );
    }

    fn range_changed(&self, display: i32, code: u8, value: f32) {
        // A run of key presses or a new drag isn't finished yet.
        if let Some(timer) = self.debounce.borrow().get(&(display, code)) {
            timer.stop();
        }
        let mut moved = vec![];
        {
            let mut st = self.st.borrow_mut();
            if display == view::EVERY {
                let mut group = st.group(code);
                let targets = group.move_to(value.round() as i32);
                for d in st.shown_displays() {
                    let raw = targets.get(&st.displays[d].info.id).and_then(|p| st.displays[d].value_at_percent(code, *p));
                    moved.extend(raw.filter(|raw| st.displays[d].value(code) != Some(*raw)).map(|raw| (d, raw)));
                }
                st.groups.insert(code, group);
            } else if st.displays.get(display as usize).is_some_and(Display::ready) {
                moved.push((display as usize, value.round() as u16));
            }
            for (d, raw) in &moved {
                st.displays[*d].dragged.insert(code, *raw);
            }
        }
        for (d, value) in moved {
            self.send(d, Command::DragTo { code, value });
        }
        self.render();
    }

    /// Slint's slider reports `released` on pointer up and on every arrow/Home/End key release. Finish the change
    /// 300 ms after the last one, so a run of key presses (or a click on the track) is one verified write.
    fn range_released(&self, display: i32, code: u8, value: f32) {
        self.range_changed(display, code, value);
        self.finish_drag(display, code);
    }

    fn finish_drag(&self, display: i32, code: u8) {
        let timer = slint::Timer::default();
        // A fired timer stays in the map (not dropped inside its own callback) until the next release replaces it.
        timer.start(slint::TimerMode::SingleShot, KEY_DEBOUNCE, move || {
            with(|c| {
                let st = c.st.borrow();
                let shown = if display == view::EVERY { st.shown_displays() } else { vec![display as usize] };
                for i in shown {
                    if let Some(value) = st.displays.get(i).and_then(|d| d.dragged.get(&code)) {
                        c.send(i, Command::EndDrag { code, value: *value, origin: Origin::Window });
                    }
                }
            })
        });
        self.debounce.borrow_mut().insert((display, code), timer);
    }

    fn control_changed(self: &Rc<Self>, display: i32, code: u8, key: &str, index: usize) {
        let st = self.st.borrow();
        if display == view::EVERY {
            let changes = view::shared_changes(&st, key, index);
            drop(st);
            for (i, code, value) in changes {
                self.send(i, Command::Set { code, value, confirmed: false, origin: Origin::Window });
            }
            return;
        }
        let i = display as usize;
        let Some(d) = st.displays.get(i) else { return };
        if code == INPUT {
            let input = view::inputs(d).get(index).map(|i| u16::from(i.code));
            drop(st);
            if let Some(input) = input {
                self.select_input(i, input);
            }
            return;
        }
        let Some(def) = d.def(code) else { return };
        let opts = view::options(d, def);
        // A switch reports its value (0/1); a combo box its option index.
        let value = if view::is_toggle(def, &opts) { Some(index as u16) } else { opts.get(index).map(|(v, _)| *v) };
        drop(st);
        if let Some(value) = value {
            self.send(i, Command::Set { code, value, confirmed: false, origin: Origin::Window });
        }
    }

    fn control_action(self: &Rc<Self>, display: i32, code: i32) {
        if display == view::EVERY {
            if code == i32::from(INPUT) {
                self.all_to_this_pc();
            }
            return;
        }
        let i = display as usize;
        match code {
            view::RESTORE => return self.restore_backup(i),
            view::FINDER => return self.open_finder(i),
            view::DROP => return self.send(i, Command::DropSuggestions),
            _ => {}
        }
        let code = code as u8;
        let st = self.st.borrow();
        let Some(def) = st.displays.get(i).and_then(|d| d.def(code)) else { return };
        if def.safety == SafetyClass::Suggested {
            let brand = def.suggested_by.as_deref().unwrap_or_default();
            let dialog = Dialog {
                title: trf("Try \"{0}\"?", &[&def.shown_name()]).into(),
                message: trf(
                    "On other {0} monitors this code is \"{1}\". On your {2} it may do something else. Add it, change it \
                     once and watch the screen. If it's wrong, choose Stop under Suggested settings.",
                    &[&brand, &def.shown_name(), &st.displays[i].shown_name()],
                )
                .into(),
                primary: tr("Add it").into(),
                secondary: tr("Cancel").into(),
                visible: true,
            };
            drop(st);
            return self.ask(dialog, Box::new(move |c| c.send(i, Command::UseSuggestion(code))));
        }
        let send = move |c: &Rc<Controller>| c.send(i, Command::Set { code, value: 1, confirmed: true, origin: Origin::Window });
        if def.safety != SafetyClass::ConfirmRequired {
            drop(st);
            send(self);
            return;
        }
        let title = def.confirm_title.as_deref().or(def.confirm_message.as_deref()).map_or_else(|| trf("Change {0}?", &[&def.shown_name()]), tr);
        let body = def.confirm_body.as_deref().map(tr).unwrap_or_default();
        let body = if st.present().len() > 1 { trf("Only for {0}. {1}", &[&st.displays[i].shown_name(), &body]) } else { body };
        let button = def.confirm_button.as_deref().map_or_else(|| tr("Continue"), tr);
        drop(st);
        self.ask(
            Dialog { title: title.into(), message: body.trim_end().into(), primary: button.into(), secondary: tr("Cancel").into(), visible: true },
            Box::new(send),
        );
    }

    fn restore_backup(&self, i: usize) {
        let message = {
            let st = self.st.borrow();
            let Some((d, time)) = st.displays.get(i).and_then(|d| Some((d, d.backup.as_ref()?))) else { return };
            trf("{0} goes back to the settings saved on {1}, before the last reset. Its input doesn't change.", &[&d.shown_name(), time])
        };
        self.ask(
            Dialog {
                title: tr("Restore the backup?").into(),
                message: message.into(),
                primary: tr("Restore").into(),
                secondary: tr("Cancel").into(),
                visible: true,
            },
            Box::new(move |c| c.send(i, Command::RestoreBackup { origin: Origin::Window })),
        );
    }

    /// Bringing displays back to this PC needs no confirmation.
    fn all_to_this_pc(&self) {
        platform::wake::nudge();
        let st = self.st.borrow();
        for i in st.shown_displays() {
            let d = &st.displays[i];
            if let Some(value) = st.this_pc(d).map(u16::from).filter(|v| d.ready() && d.value(INPUT) != Some(*v)) {
                self.send(i, Command::Set { code: INPUT, value, confirmed: true, origin: Origin::Window });
            }
        }
    }

    /// The Day and Night tiles.
    fn apply_shown_preset(&self, night: bool) {
        let st = self.st.borrow();
        for i in st.shown_displays().into_iter().filter(|i| st.displays[*i].ready()) {
            let saved = st.display_settings(&st.displays[i]);
            let preset = if night { saved.night } else { saved.day };
            self.send(i, Command::ApplyPreset { preset, origin: Origin::Window });
        }
    }

    /// "Use what's on now".
    fn save_preset(self: &Rc<Self>, i: usize, night: bool) {
        let mut st = self.st.borrow_mut();
        let Some(d) = st.displays.get(i).filter(|d| d.ready()) else { return };
        let (b, c, m) = (d.value(BRIGHTNESS), d.value(CONTRAST), d.value(COLOUR_MODE));
        st.edit_display_settings(i, |saved| {
            let p = if night { &mut saved.night } else { &mut saved.day };
            *p = Preset {
                name: p.name.clone(),
                brightness: b.map_or(p.brightness, u32::from),
                contrast: c.map_or(p.contrast, u32::from),
                colour_mode: m.and_then(|m| u8::try_from(m).ok()).or(p.colour_mode),
            };
        });
        drop(st);
        let saved = if night { tr("Saved as Night") } else { tr("Saved as Day") };
        if self.save_file() {
            self.show_toast(&self.named(i, &saved));
        }
        self.render();
    }

    /// A slider under "Set Day and Night values".
    fn preset_changed(&self, i: usize, night: bool, code: u8, value: u32) {
        self.st.borrow_mut().edit_display_settings(i, |saved| {
            let p = if night { &mut saved.night } else { &mut saved.day };
            if code == BRIGHTNESS { p.brightness = value } else { p.contrast = value }
        });
        self.save_file();
        self.render();
    }

    /// Writes the settings file. Says so in the window and returns false when that fails.
    fn save_file(&self) -> bool {
        let result = self.store.save(&self.st.borrow().settings);
        if let Err(e) = &result {
            log::write(&format!("Settings save failed: {e}"));
            self.show_toast(&trf("Couldn't save settings: {0}", &[&e]));
        }
        result.is_ok()
    }

    /// Saves, re-applies and re-renders.
    fn save_settings(self: &Rc<Self>) {
        self.save_file();
        self.apply_settings();
        self.render();
    }

    /// Settings → Language: 0 = follow the system, else `i18n::LANGUAGES[index - 1]`. Saved, then applied at once:
    /// the Rust text (setup cards, tray tip, window) is built again and Slint switches its own.
    fn set_language(self: &Rc<Self>, index: i32) {
        let code = usize::try_from(index)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| i18n::LANGUAGES.get(i))
            .map(|(code, _)| (*code).to_string());
        self.st.borrow_mut().settings.language = code.clone();
        crate::set_language(code.as_deref());
        crate::select_ui_language();
        self.refresh_setup_hints();
        self.save_settings();
        self.update_tray();
        self.render_editor();
    }

    /// The banner's button: leave safe mode, or look for the displays again.
    fn banner_action(&self) {
        let shown = self.st.borrow().shown_displays();
        let mut leave = vec![];
        {
            let mut st = self.st.borrow_mut();
            for i in &shown {
                let d = &mut st.displays[*i];
                if d.safe_mode {
                    d.caps_requested = false; // the read asked for on connect was dropped in safe mode
                    leave.push(*i);
                }
            }
            if leave.is_empty() {
                for i in &shown {
                    let d = &mut st.displays[*i];
                    d.retrying = !d.ready();
                    d.retried = false;
                }
            }
        }
        for i in &leave {
            self.send(*i, Command::SetSafeMode(false));
            self.send(*i, Command::RecheckAfterEvent); // read the capabilities skipped in safe mode
        }
        if leave.is_empty() {
            self.scan();
            shown.iter().for_each(|i| self.send(*i, Command::RequestReconnect));
            self.retry_timer.start(slint::TimerMode::SingleShot, Duration::from_secs(16), || {
                with(|c| {
                    for d in &mut c.st.borrow_mut().displays {
                        d.retried |= std::mem::take(&mut d.retrying);
                    }
                    c.render();
                })
            });
        }
        self.render();
    }

    // ---------------------------------------------------------------------------------------------------------
    // Shortcut editor

    fn edit_hotkey(self: &Rc<Self>, index: usize) {
        let Some(action) = Action::ALL.get(index).copied() else { return };
        let original = self.st.borrow().settings.hotkeys.get(&action).cloned().unwrap_or_default();
        if let Some(h) = self.hotkeys.borrow_mut().as_mut() {
            h.suspend();
        }
        *self.editor.borrow_mut() =
            Some(EditorState { action, result: original.clone(), original, held: (false, false, false, false) });
        self.render_editor();
    }

    fn editor_key(self: &Rc<Self>, text: &str, mods: (bool, bool, bool, bool), pressed: bool) {
        {
            let mut ed = self.editor.borrow_mut();
            let Some(ed) = ed.as_mut() else { return };
            ed.held = mods;
            if pressed {
                if let Some(vk) = vk_of(text) {
                    let (ctrl, alt, shift, meta) = mods;
                    let bit = |on: bool, m: u8| if on { m } else { 0 };
                    let bits = bit(alt, Gesture::MOD_ALT)
                        | bit(ctrl, Gesture::MOD_CONTROL)
                        | bit(shift, Gesture::MOD_SHIFT)
                        | bit(meta, Gesture::MOD_WIN);
                    ed.result = match Gesture::try_create(bits, vk) {
                        Some(g) => g.to_string(),
                        None => format!("!{bits}:{vk}"), // invalid: rendered as an error below
                    };
                    ed.held = (false, false, false, false);
                } else if !is_modifier(text) {
                    ed.result = "!key".into();
                }
            }
        }
        self.render_editor();
    }

    fn editor_validation(&self, ed: &EditorState) -> (Severity, String, String, bool) {
        if ed.result == "!key" {
            return (
                Severity::Error,
                tr("This key can't be used"),
                tr("Use a letter, number, arrow, Home, End, Page Up, Page Down, Insert, Delete or function key."),
                false,
            );
        }
        if ed.result.starts_with('!') {
            return (Severity::Error, tr("This shortcut isn't valid"), trf("Start with {0}.", &[&keys_hint()]), false);
        }
        let st = self.st.borrow();
        if !ed.result.is_empty() {
            if let Some(other) = Action::ALL.iter().find(|a| {
                **a != ed.action && st.settings.hotkeys.get(a).is_some_and(|g| g.eq_ignore_ascii_case(&ed.result))
            }) {
                return (Severity::Warning, trf("{0} already uses this shortcut", &[&tr(other.label())]), tr("Choose a different combination."), false);
            }
        }
        let changed = !ed.result.eq_ignore_ascii_case(&ed.original);
        (Severity::Info, String::new(), String::new(), changed)
    }

    fn render_editor(&self) {
        let Some(ui) = self.visible_window() else { return };
        let ed = self.editor.borrow();
        let app = ui.global::<App>();
        let Some(ed) = ed.as_ref() else {
            app.set_editor(ShortcutEditor::default());
            return;
        };
        let (severity, title, message, can_save) = self.editor_validation(ed);
        let (ctrl, alt, shift, meta) = ed.held;
        let live = ctrl || alt || shift || meta;
        let keys: Vec<String> = if live {
            let mut k = vec![];
            if ctrl { k.push("Ctrl".to_string()) }
            if alt { k.push(view::keycaps("Alt").remove(0)) }
            if shift { k.push("Shift".to_string()) }
            if meta { k.push(view::keycaps("Win").remove(0)) }
            k
        } else if ed.result.starts_with('!') {
            vec![]
        } else {
            view::keycaps(&ed.result)
        };
        app.set_editor(ShortcutEditor {
            visible: true,
            action: tr(ed.action.label()).into(),
            keys: ModelRc::new(VecModel::from(keys.into_iter().map(SharedString::from).collect::<Vec<_>>())),
            live,
            severity,
            error_title: title.into(),
            error_message: message.into(),
            hint: trf("Shortcuts start with {0}, and can include Shift.", &[&keys_hint()]).into(),
            can_save,
            can_clear: !ed.result.is_empty() && !ed.original.is_empty(),
        });
    }

    fn editor_close(self: &Rc<Self>, save: bool) {
        let ed = self.editor.borrow_mut().take();
        if let (true, Some(ed)) = (save, ed) {
            self.st.borrow_mut().settings.hotkeys.insert(ed.action, ed.result);
            self.save_settings(); // re-registers
        } else {
            self.register_hotkeys();
        }
        self.render_editor();
        self.render();
    }

    fn editor_reset(self: &Rc<Self>) {
        let conflict = {
            let mut ed = self.editor.borrow_mut();
            let Some(ed) = ed.as_mut() else { return };
            let default = ed.action.default_gesture();
            let st = self.st.borrow();
            let other = Action::ALL
                .iter()
                .copied()
                .find(|a| *a != ed.action && st.settings.hotkeys.get(a).is_some_and(|g| g.eq_ignore_ascii_case(default)));
            if other.is_none() {
                ed.result = default.to_string();
                ed.held = (false, false, false, false);
            }
            other.map(|o| (ed.action, o))
        };
        self.render_editor();
        if let Some((this, other)) = conflict {
            // The conflict dialog: one OK button, the result is left unchanged.
            let dialog = Dialog {
                visible: true,
                title: trf("{0} can't use its default shortcut", &[&tr(this.label())]).into(),
                message: trf(
                    "{0} already uses {1}. Change that shortcut first.",
                    &[&tr(other.label()), &view::keycaps(this.default_gesture()).join("+")],
                )
                .into(),
                primary: SharedString::new(),
                secondary: tr("OK").into(),
            };
            self.ask(dialog, Box::new(|_| {}));
        }
    }

    // ---------------------------------------------------------------------------------------------------------
    // Finder

    fn open_finder(&self, i: usize) {
        {
            let mut st = self.st.borrow_mut();
            if i >= st.displays.len() {
                return;
            }
            st.finder = FinderState::default();
            st.finder_display = Some(i);
        }
        self.render();
        if let Some(ui) = self.visible_window() {
            ui.global::<App>().set_finder_open(true);
        }
    }

    fn finder_run(&self, command: Command) {
        let Some(i) = self.st.borrow().finder_display else { return };
        self.st.borrow_mut().finder.busy = true;
        self.render();
        self.send(i, command);
    }

    fn on_finder(&self, event: FinderEvent) {
        let mut st = self.st.borrow_mut();
        let f = &mut st.finder;
        f.busy = false;
        match event {
            FinderEvent::Snapshot { count } => {
                f.snapshot_count = Some(count);
                f.status = None;
            }
            FinderEvent::NoSnapshot => f.status = Some((Severity::Warning, tr("Take a snapshot first."))),
            FinderEvent::Refused(kind) => {
                let text = match kind {
                    ResultKind::SafeMode => tr("Safe mode is on, so the finder doesn't read the monitor. Leave safe mode first."),
                    ResultKind::Asleep => tr("The monitor is asleep or this PC is locked. Try again once it's awake."),
                    _ => tr("The monitor didn't answer. Try again."),
                };
                f.status = Some((Severity::Warning, text));
            }
            FinderEvent::Changes(changes) => {
                f.status = Some(if changes.is_empty() {
                    (Severity::Info, tr("Nothing changed. Make sure the setting really changed on screen, then compare again."))
                } else {
                    (Severity::Info, tr("Select a change to name it."))
                });
                f.changes = changes;
                f.selected = None;
                if f.changes.len() == 1 {
                    drop(st);
                    self.finder_select(0);
                    return;
                }
            }
            FinderEvent::Saved { code, result } => {
                let name = f.name.clone();
                f.status = Some(match result {
                    Ok(()) => (Severity::Success, trf("Saved \"{0}\" ({1}). It now appears in Monitor settings.", &[&name, &format!("0x{code:02X}")])),
                    Err(e) => (Severity::Error, trf("Couldn't save: {0}", &[&e])),
                });
            }
        }
        drop(st);
        self.render();
    }

    fn finder_select(&self, index: usize) {
        let mut st = self.st.borrow_mut();
        let Some(change) = st.finder.changes.get(index).cloned() else { return };
        let Some(display) = st.finder_display.map(|i| &st.displays[i]) else { return };
        let def = display.def(change.code).cloned();
        let named = def.as_ref().filter(|d| d.safety != SafetyClass::ReadOnlyUntilNamed);
        let listed: Option<Vec<u16>> = display
            .controls
            .capabilities
            .vcp
            .get(&change.code)
            .cloned()
            .flatten()
            .map(|l| l.into_iter().map(u16::from).collect());
        let values: Vec<u16> = listed.unwrap_or_else(|| vec![change.before, change.after]);
        let rows = values
            .into_iter()
            .map(|v| {
                let hex = format!("0x{v:02X}");
                let caption = if v == change.before {
                    trf("{0} (before)", &[&hex])
                } else if v == change.after {
                    trf("{0} (now)", &[&hex])
                } else {
                    hex
                };
                let label = named.and_then(|d| u8::try_from(v).ok().and_then(|b| d.value_labels.get(&b).cloned())).unwrap_or_default();
                (v, caption, label)
            })
            .collect();
        let f = &mut st.finder;
        f.selected = Some(index);
        f.name = named.map(|d| d.name.clone()).unwrap_or_default();
        f.values = rows;
        f.form += 1;
        drop(st);
        self.render();
    }

    fn finder_save(&self) {
        let mut st = self.st.borrow_mut();
        let Some(display) = st.finder_display else { return };
        let f = &mut st.finder;
        let Some(change) = f.selected.and_then(|i| f.changes.get(i)).cloned() else { return };
        let name = f.name.trim().to_string();
        if name.is_empty() {
            f.status = Some((Severity::Warning, tr("Enter a name for the setting first.")));
            drop(st);
            self.render();
            return;
        }
        let labels: BTreeMap<u8, String> = f
            .values
            .iter()
            .filter(|(_, _, l)| !l.trim().is_empty())
            .filter_map(|(v, _, l)| Some((u8::try_from(*v).ok()?, l.trim().to_string())))
            .collect();
        f.name = name.clone();
        f.busy = true;
        drop(st);
        let def = ControlDefinition::new(change.code, name, ControlKind::Enum, Section::Advanced, SafetyClass::Normal, labels);
        self.send(display, Command::SaveOverlay(Box::new(def)));
        self.render();
    }
}

// -------------------------------------------------------------------------------------------------------------
// Automatic Day/Night

impl Controller {
    /// Runs the 60 s schedule tick while a mode is on; stops it otherwise.
    fn arm_auto(&self) {
        if self.st.borrow().settings.auto_day_night == AutoMode::Off {
            self.auto_timer.stop();
            self.forget_auto_phase();
        } else if !self.auto_timer.running() {
            self.auto_timer.start(slint::TimerMode::Repeated, AUTO_EVERY, || with(|c| c.auto_tick()));
        }
    }

    /// The schedule changed: the next tick applies again, and so does the next start (the saved phase is dropped too).
    fn forget_auto_phase(&self) {
        let mut st = self.st.borrow_mut();
        st.displays.iter_mut().for_each(|d| d.auto_phase = None);
        st.settings.displays.values_mut().for_each(|s| s.last_phase = None);
    }

    /// Applies Day or Night to each display whose scheduled phase differs from the one applied to it last. The latest
    /// event at or before now wins, so a change missed during sleep is caught up on wake.
    fn auto_tick(&self) {
        // A command-line run does what it was asked, not what the schedule says.
        if self.headless.get() {
            return;
        }
        let mut st = self.st.borrow_mut();
        let Some(phase) = schedule::current(&st.settings.auto_day_night, localtime::unix_now(), localtime::utc_offset()) else {
            return;
        };
        let due = st.auto_due(phase);
        drop(st);
        for (i, preset) in due {
            self.send(i, Command::ApplyPreset { preset, origin: Origin::Schedule });
        }
    }

    /// 0 = off, 1 = at set times, 2 = at sunrise and sunset (uses the remembered times or place).
    fn set_auto_mode(self: &Rc<Self>, index: i32) {
        {
            let mut st = self.st.borrow_mut();
            st.auto_note.clear();
            let (day, night) = st.settings.auto_times;
            st.settings.auto_day_night = match index {
                1 => AutoMode::Times { day, night },
                2 => match st.settings.auto_location {
                    Some((lat, lon)) => AutoMode::Sun { lat, lon },
                    None => {
                        st.auto_note = tr("Enter your latitude and longitude, then Save.");
                        AutoMode::Off
                    }
                },
                _ => AutoMode::Off,
            };
        }
        self.forget_auto_phase();
        self.save_settings();
        self.auto_tick();
    }

    fn save_auto_times(self: &Rc<Self>, day: &str, night: &str) {
        let (Some(day), Some(night)) = (parse_hhmm(day), parse_hhmm(night)) else {
            self.st.borrow_mut().auto_note = tr("Use 24-hour times like 07:00 and 19:30.");
            self.render();
            return;
        };
        if day == night {
            self.st.borrow_mut().auto_note = tr("Day and Night need different times.");
            self.render();
            return;
        }
        {
            let mut st = self.st.borrow_mut();
            st.auto_note.clear();
            st.settings.auto_times = (day, night);
            st.settings.auto_day_night = AutoMode::Times { day, night };
        }
        self.forget_auto_phase();
        self.save_settings();
        self.auto_tick();
    }

    fn save_auto_location(self: &Rc<Self>, lat: &str, lon: &str) {
        let parse = |t: &str, limit: f64| t.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.abs() <= limit);
        let (Some(lat), Some(lon)) = (parse(lat, 90.0), parse(lon, 180.0)) else {
            self.st.borrow_mut().auto_note =
                tr("Latitude is -90 to 90 and longitude -180 to 180, in degrees (north and east are positive).");
            self.render();
            return;
        };
        {
            let mut st = self.st.borrow_mut();
            st.auto_note.clear();
            st.settings.auto_location = Some((lat, lon));
            st.settings.auto_day_night = AutoMode::Sun { lat, lon };
        }
        self.forget_auto_phase();
        self.save_settings();
        self.auto_tick();
    }
}

/// Wayland ignores `focus_window`, and a window only takes focus with the launcher's activation token when it is
/// created: for one that is already open, drop the token and ask for attention instead (GNOME shows "is ready",
/// KDE highlights its taskbar entry).
#[cfg(target_os = "linux")]
fn raise_on_wayland(ui: &MainWindow) {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use slint::winit_030::winit::window::UserAttentionType;
    let _ = platform::instance::take_activation_token();
    ui.window().with_winit_window(|w| {
        if matches!(w.window_handle().map(|h| h.as_raw()), Ok(RawWindowHandle::Wayland(_))) {
            w.request_user_attention(Some(UserAttentionType::Informational));
        }
    });
}

/// A command-line error's output: `text` on stderr, or `{"error":…}` on stdout with `--json`.
pub fn failure(text: &str, exit: i32, json: bool) -> Reply {
    if json {
        Reply { exit, stdout: format!("{{\"error\":{}}}\n", json_str(text)), ..Reply::default() }
    } else {
        Reply { exit, stderr: format!("{text}\n"), ..Reply::default() }
    }
}

/// `--list`: name, connection and whether the app can control it; exit 1 when the OS can't list displays.
pub fn list_output(found: Result<Vec<DisplayInfo>, String>, json: bool) -> Reply {
    let displays = match found {
        Ok(displays) => displays,
        Err(e) => return failure(&format!("Can't list displays: {e}"), 1, json),
    };
    let rows = displays.iter().map(|d| {
        if json {
            format!(
                "{{\"name\":{},\"id\":{},\"connection\":{},\"builtIn\":{}}}",
                json_str(&d.name),
                json_str(&d.id),
                json_str(d.connection.label()),
                d.built_in
            )
        } else if d.built_in {
            format!("{} (built-in)", d.name)
        } else {
            [d.name.as_str(), d.connection.label()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")
        }
    });
    let rows: Vec<String> = rows.collect();
    let stdout = match (json, rows.is_empty()) {
        (true, _) => format!("[{}]", rows.join(",")),
        (false, true) => "No display found".to_string(),
        (false, false) => rows.join("\n"),
    };
    Reply { stdout: format!("{stdout}\n"), ..Reply::default() }
}

/// Why nothing can be done with `targets`. The command line asks inside `i18n::english`.
fn not_connected_text(st: &State, targets: &[usize]) -> String {
    match targets {
        [] => tr("No display is connected"),
        [i] => {
            let d = &st.displays[*i];
            if d.info.built_in {
                view::no_panel_text(d)
            } else if d.status == MonitorStatus::NotResponding {
                trf("{0} isn't responding. DDC/CI may be off", &[&d.shown_name()])
            } else {
                trf("{0} isn't connected", &[&d.shown_name()])
            }
        }
        _ => tr("None of the displays is responding. DDC/CI may be off"),
    }
}

/// `--get`: (key, text, JSON value).
fn get_fields(d: &Display, target: GetTarget) -> Vec<(&'static str, String, String)> {
    let wants = |t: GetTarget| target == GetTarget::All || target == t;
    let mut fields = vec![];
    for (t, code, key) in [(GetTarget::Brightness, BRIGHTNESS, "brightness"), (GetTarget::Contrast, CONTRAST, "contrast")] {
        if let Some(v) = d.value(code).filter(|_| wants(t)) {
            fields.push((key, v.to_string(), v.to_string()));
        }
    }
    if let Some(l) = d.value(INPUT).filter(|_| wants(GetTarget::Input)).map(|v| view::input_label(d, v)) {
        fields.push(("input", l.clone(), json_str(&l)));
    }
    let mode = d.value(COLOUR_MODE).filter(|_| wants(GetTarget::ColourMode));
    if let Some(l) = mode.and_then(|v| d.def(COLOUR_MODE).map(|def| view::label(def, v))) {
        fields.push(("colourMode", l.clone(), json_str(&l)));
    }
    fields
}

/// A write's log line: "ThinkVision P32p-20: Brightness 10 (command line): Ok".
fn result_line(name: &str, origin: Origin, result: &WriteResult) -> String {
    let from = match origin {
        Origin::Window => "window",
        Origin::Hotkey => "shortcut",
        Origin::Tray => "tray",
        Origin::Cli => "command line",
        Origin::Schedule => "automatic Day/Night",
    };
    format!("{name}: {} ({from}): {:?}", result.log, result.kind)
}

/// The modifier keys a shortcut starts with, by OS.
fn keys_hint() -> String {
    if cfg!(target_os = "macos") {
        tr("Control, Option or Command")
    } else if cfg!(target_os = "linux") {
        tr("Ctrl, Alt or Super")
    } else {
        tr("Ctrl, Alt or the Windows key")
    }
}

/// "7:05" / "07:05" → minutes after midnight.
fn parse_hhmm(text: &str) -> Option<u16> {
    let (h, m) = text.trim().split_once(':')?;
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// A JSON string literal.
pub fn json_str(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// -------------------------------------------------------------------------------------------------------------
// Key mapping for the shortcut editor: Slint key text → Win32 virtual key.

fn is_modifier(text: &str) -> bool {
    matches!(text.chars().next(), Some('\u{10}'..='\u{18}'))
}

fn vk_of(text: &str) -> Option<u16> {
    let mut chars = text.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    let named = match c {
        '\u{F700}' => 0x26, // Up
        '\u{F701}' => 0x28, // Down
        '\u{F702}' => 0x25, // Left
        '\u{F703}' => 0x27, // Right
        '\u{F704}'..='\u{F71B}' => 0x70 + (c as u16 - 0xF704), // F1–F24
        '\u{F727}' => 0x2D, // Insert
        '\u{7F}' => 0x2E,   // Delete
        '\u{F729}' => 0x24, // Home
        '\u{F72B}' => 0x23, // End
        '\u{F72C}' => 0x21, // PageUp
        '\u{F72D}' => 0x22, // PageDown
        _ => 0,
    };
    if named != 0 {
        return Some(named);
    }
    // Slint reports the character the key typed ("!" for Shift+1, "&" for 1 on AZERTY): ask the layout which key.
    layout_vk(c).or(match c {
        'a'..='z' => Some(c.to_ascii_uppercase() as u16),
        'A'..='Z' | '0'..='9' => Some(c as u16),
        _ => None,
    })
}

/// The letter or digit key that types `c` on the active keyboard layout (`VkKeyScanExW`).
#[cfg(windows)]
fn layout_vk(c: char) -> Option<u16> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, VkKeyScanExW};
    let mut buf = [0u16; 2];
    let &mut [unit] = c.encode_utf16(&mut buf) else { return None };
    // SAFETY: plain Win32 calls with no pointers; layout 0 = this thread's.
    let scan = unsafe { VkKeyScanExW(unit, GetKeyboardLayout(0)) };
    let vk = (scan as u16) & 0xFF;
    (scan != -1 && matches!(vk, 0x30..=0x39 | 0x41..=0x5A)).then_some(vk)
}

/// No layout API here: the US layout's shifted digits map back to their digit keys.
#[cfg(not(windows))]
fn layout_vk(c: char) -> Option<u16> {
    ")!@#$%^&*(".find(c).map(|i| 0x30 + i as u16)
}

// -------------------------------------------------------------------------------------------------------------
// Window callbacks

fn wire(ui: &MainWindow) {
    let app = ui.global::<App>();
    app.on_pick_display(|d| with(|c| c.pick_display(d)));
    app.on_toggle_expand(|key| with(|c| c.toggle_expand(&key)));
    app.on_select_input(|code| {
        with(|c| {
            let shown = c.st.borrow().shown();
            if let Shown::One(i) = shown {
                c.select_input(i, code as u16);
            }
        })
    });
    app.on_range_changed(|d, code, v| with(|c| c.range_changed(d, code as u8, v)));
    app.on_range_released(|d, code, v| with(|c| c.range_released(d, code as u8, v)));
    app.on_control_changed(|d, code, key, i| with(|c| c.control_changed(d, code as u8, &key, i as usize)));
    app.on_control_action(|d, code| with(|c| c.control_action(d, code)));
    app.on_apply_preset(|i| with(|c| c.apply_shown_preset(i == 1)));
    app.on_save_preset(|d, i| with(|c| c.save_preset(d as usize, i == 1)));
    app.on_preset_changed(|d, i, code, v| with(|c| c.preset_changed(d as usize, i == 1, code as u8, v.round() as u32)));
    app.on_edit_preset(|i| {
        with(|c| {
            c.st.borrow_mut().editing_night = i == 1;
            c.render();
        })
    });
    app.on_banner_action(|| with(|c| c.banner_action()));
    app.on_set_auto_mode(|i| with(|c| c.set_auto_mode(i)));
    app.on_save_auto_times(|day, night| with(|c| c.save_auto_times(&day, &night)));
    app.on_save_auto_location(|lat, lon| with(|c| c.save_auto_location(&lat, &lon)));
    app.on_dialog_result(|yes| with(|c| c.on_dialog_result(yes)));
    app.on_set_background(|on| {
        with(|c| {
            c.st.borrow_mut().settings.background_mode = on;
            c.save_settings();
        })
    });
    app.on_set_language(|i| with(|c| c.set_language(i)));
    app.on_set_follow_laptop(|on| {
        with(|c| {
            c.st.borrow_mut().settings.follow_laptop = on;
            c.save_settings();
        })
    });
    app.on_set_start(|on| {
        with(|c| {
            c.st.borrow_mut().settings.start_with_windows = on;
            c.save_settings();
        })
    });
    app.on_set_this_pc(|d, i| {
        with(|c| {
            {
                let mut st = c.st.borrow_mut();
                let input = st.displays.get(d as usize).and_then(|d| view::inputs(d).get(i as usize).map(|i| i.code));
                if let Some(code) = input {
                    st.edit_display_settings(d as usize, |s| s.this_pc_input = Some(code));
                }
            }
            c.save_file();
            c.render();
        })
    });
    app.on_set_shortcut_target(|i| {
        with(|c| {
            if let Some(target) = view::TARGETS.get(i as usize) {
                c.st.borrow_mut().settings.shortcut_target = *target;
            }
            c.save_file();
            c.render();
        })
    });
    app.on_set_auto_target(|i| {
        with(|c| {
            c.st.borrow_mut().settings.auto_target = if i == 0 { Target::All } else { Target::Chosen };
            c.save_file();
            c.auto_tick();
            c.render();
        })
    });
    app.on_run_setup_fix(|id| with(|c| c.run_setup_fix(&id)));
    app.on_copy_text(|text| {
        with(|c| {
            let ok = crate::clipboard::set(&text);
            c.show_toast(&if ok { tr("Copied") } else { tr("Couldn't copy") });
        })
    });
    app.on_edit_hotkey(|i| with(|c| c.edit_hotkey(i as usize)));
    app.on_editor_key(|text, ctrl, alt, shift, meta, pressed| with(|c| c.editor_key(&text, (ctrl, alt, shift, meta), pressed)));
    app.on_editor_save(|| with(|c| c.editor_close(true)));
    app.on_editor_cancel(|| with(|c| c.editor_close(false)));
    app.on_editor_clear(|| {
        with(|c| {
            if let Some(ed) = c.editor.borrow_mut().as_mut() {
                ed.result.clear();
            }
            c.editor_close(true);
        })
    });
    app.on_editor_reset(|| with(|c| c.editor_reset()));
    app.on_finder_snapshot(|| with(|c| c.finder_run(Command::FinderSnapshot)));
    app.on_finder_compare(|| with(|c| c.finder_run(Command::FinderCompare)));
    app.on_finder_select(|i| with(|c| c.finder_select(i as usize)));
    app.on_finder_name_edited(|t| with(|c| c.st.borrow_mut().finder.name = t.to_string()));
    app.on_finder_value_edited(|i, t| {
        with(|c| {
            if let Some(row) = c.st.borrow_mut().finder.values.get_mut(i as usize) {
                row.2 = t.to_string();
            }
        })
    });
    app.on_finder_save(|| with(|c| c.finder_save()));
    #[cfg(windows)]
    {
        app.on_update_restart(|| with(|c| c.updater(|u| u.restart())));
        app.on_update_check(|| with(|c| c.updater(|u| u.check())));
        app.on_update_dismiss(|| with(|c| c.updater(|u| u.dismiss())));
        app.on_update_set_automatic(|on| with(|c| c.updater(|u| u.set_automatic(on))));
        app.on_update_page(|| {
            with(|c| {
                if let Some(view) = c.update.borrow().as_ref() {
                    crate::updates::open_page(view);
                }
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A script's second command must not print the first one's result when that comes in after its time limit.
    #[test]
    fn a_late_answer_belongs_to_the_command_that_timed_out() {
        let mut owed = Owed::default();
        owed.sent(0, 1); // times out
        owed.sent(1, 1);
        owed.sent(0, 2);

        assert_eq!(owed.answered(0), Some(1));
        assert_eq!(owed.answered(0), Some(2));
        assert_eq!(owed.answered(1), Some(1));
        assert_eq!(owed.answered(0), None);
    }

    /// The log must read as a sentence, not as Rust's debug output (`Cli Some(16) None: Ok Brightness 10`), and in
    /// English whatever the window's language.
    #[test]
    fn write_results_log_as_plain_words() {
        let ok = WriteResult {
            outcome: WriteOutcome::Ok,
            kind: ResultKind::Ok,
            message: "Helligkeit 10".into(),
            log: "Brightness 10".into(),
            value: Some(10),
            kept: None,
        };
        assert_eq!(result_line("ThinkVision P32p-20", Origin::Cli, &ok), "ThinkVision P32p-20: Brightness 10 (command line): Ok");
        let kept =
            WriteResult { outcome: WriteOutcome::Blocked, kind: ResultKind::Kept, log: "Contrast remains 5".into(), value: None, kept: Some(5), ..ok };
        assert_eq!(result_line("HP E243", Origin::Hotkey, &kept), "HP E243: Contrast remains 5 (shortcut): Kept");
    }
}
