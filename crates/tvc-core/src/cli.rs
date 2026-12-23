//! Command-line verbs: `--preset day|night`, `--input hdmi|dp|usbc|this`, `--step brightness=+5`,
//! `--get brightness|contrast|input|colour-mode|all`, `--list`, `--help`, `--version`, plus the flags `--display`,
//! `--startup` and `--json`. `--x value` and `--x=value` both work, case-insensitively. Every argument must be valid,
//! or [`parse`] returns a [`CliError`] (exit [`EXIT_USAGE`]); of several valid verbs the first wins. `--help` (`-h`,
//! `/?`) wins wherever it appears, even next to a bad argument. A `thinkvision://…` argument (how the OS opens a
//! link) counts as a verb; see [`parse_url`]. No verb gives [`CliCommand::Show`].

use crate::result::ResultKind;

const MAX_STEP: i32 = 100;

// The first name per code is the canonical one `format` writes.
const INPUTS: [(&str, Option<u8>); 6] =
    [("hdmi", Some(0x11)), ("dp", Some(0x0F)), ("displayport", Some(0x0F)), ("usbc", Some(0x31)), ("usb-c", Some(0x31)), ("this", None)];
const STEPS: [(&str, u8); 2] = [("brightness", 0x10), ("contrast", 0x12)];
const TARGETS: [(&str, GetTarget); 6] = [("brightness", GetTarget::Brightness), ("contrast", GetTarget::Contrast),
    ("input", GetTarget::Input), ("colour-mode", GetTarget::ColourMode), ("color-mode", GetTarget::ColourMode),
    ("all", GetTarget::All)];

/// Exit code for a [`CliError`]; the same number as "out of range".
pub const EXIT_USAGE: i32 = 2;

/// What `--get` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GetTarget {
    Brightness,
    Contrast,
    Input,
    ColourMode,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliCommand {
    /// Open the window.
    Show,
    Preset { night: bool },
    /// `None` = this PC's input (`ThisMachineInput`).
    Input(Option<u8>),
    Step { code: u8, delta: i32 },
    /// Read and print.
    Get(GetTarget),
    /// Print the displays attached to this PC; never talks to a monitor.
    List,
    /// Print [`help`].
    Help,
    /// Print [`version_line`].
    Version,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub command: CliCommand,
    /// `--startup`: start in the tray without a window.
    pub startup: bool,
    /// `--json`: print results as JSON.
    pub json: bool,
    /// `--display <name>`: which display the verb acts on; None = the one chosen in the app.
    pub display: Option<String>,
}

/// A malformed command line: [`usage_error`] on stderr and exit [`EXIT_USAGE`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliError {
    pub message: String,
}

pub fn parse<S: AsRef<str>>(args: &[S]) -> Result<Parsed, CliError> {
    let mut parsed = Parsed { command: CliCommand::Show, startup: false, json: false, display: None };
    let (mut command, mut help, mut version, mut error) = (None, false, false, None);
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_ref();
        i += 1;
        let outcome = if arg == "-h" || arg == "/?" {
            help = true;
            Ok(None)
        } else if arg == "-V" {
            version = true;
            Ok(None)
        } else if let Some(rest) = arg.strip_prefix("--") {
            let (typed, inline) = match rest.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (rest, None),
            };
            let name = typed.to_lowercase();
            let flag = match name.as_str() {
                "startup" => Some(&mut parsed.startup),
                "json" => Some(&mut parsed.json),
                "help" => Some(&mut help),
                "version" => Some(&mut version),
                _ => None,
            };
            match (flag, inline) {
                (Some(_), Some(_)) => Err(format!("'--{typed}' takes no value")),
                (Some(flag), None) => {
                    *flag = true;
                    Ok(None)
                }
                (None, Some(_)) if name == "list" => Err(format!("'--{typed}' takes no value")),
                (None, None) if name == "list" => Ok(Some(CliCommand::List)),
                (None, _) if matches!(name.as_str(), "preset" | "input" | "step" | "get" | "display") => {
                    let value = inline.or_else(|| {
                        let next = args.get(i)?.as_ref();
                        (!next.starts_with('-') && next != "/?").then(|| {
                            i += 1;
                            next
                        })
                    });
                    match value.map(str::trim).filter(|v| !v.is_empty()) {
                        Some(v) if name == "display" => {
                            parsed.display.get_or_insert_with(|| v.to_string());
                            Ok(None)
                        }
                        Some(v) => parse_verb(&name, v).map(Some),
                        None => Err(format!("'--{typed}' needs a value ({})", choices(&name))),
                    }
                }
                (None, _) => Err(format!("unknown option '--{typed}'")),
            }
        } else if is_url(arg) {
            url_command(arg).map(Some)
        } else if arg.starts_with('-') {
            Err(format!("unknown option '{arg}'"))
        } else {
            Err(format!("unexpected argument '{arg}'"))
        };
        match outcome {
            Ok(Some(verb)) => {
                command.get_or_insert(verb);
            }
            Ok(None) => {}
            Err(message) => {
                error.get_or_insert(message);
            }
        }
    }
    parsed.command = match (help, version, error) {
        (true, _, _) => CliCommand::Help,
        (_, _, Some(message)) => return Err(CliError { message }),
        (_, true, None) => CliCommand::Version,
        (_, false, None) => command.unwrap_or(CliCommand::Show),
    };
    if let (Some(display), CliCommand::Show) = (&parsed.display, parsed.command) {
        return Err(CliError { message: format!("'--display {display}' needs a verb (--preset, --input, --step or --get)") });
    }
    Ok(parsed)
}

/// `ThinkVision Control <version>`, for `--version`.
pub fn version_line() -> String {
    format!("ThinkVision Control {}", env!("CARGO_PKG_VERSION"))
}

/// What a [`CliError`] prints: its message and one line pointing at `--help`.
pub fn usage_error(e: &CliError) -> String {
    format!("{}\nRun with --help for usage.", e.message)
}

/// A `thinkvision:` link, case-insensitive, with or without `//` and a trailing `/`:
/// `open`, `preset/day|night`, `input/hdmi|dp|displayport|usbc|usb-c|this`, `step/brightness|contrast/+N|-N`,
/// `get/brightness|contrast|input|colour-mode|color-mode|all`. None when it isn't one of these.
pub fn parse_url(url: &str) -> Option<CliCommand> {
    url_command(url).ok()
}

fn url_command(url: &str) -> Result<CliCommand, String> {
    let unknown = || format!("'{}' is not a known thinkvision: link", url.trim());
    if !is_url(url) {
        return Err(unknown());
    }
    let lower = url.trim().to_lowercase().replace("%2b", "+");
    let path = lower["thinkvision:".len()..].trim_start_matches('/').trim_end_matches('/');
    let parts: Vec<&str> = path.split('/').collect();
    match parts[..] {
        ["" | "open"] => Ok(CliCommand::Show),
        ["preset" | "input" | "get", value] => parse_verb(parts[0], value),
        ["step", target, delta] => parse_verb("step", &format!("{target}={delta}")),
        _ => Err(unknown()),
    }
}

fn is_url(arg: &str) -> bool {
    arg.trim().get(..12).is_some_and(|scheme| scheme.eq_ignore_ascii_case("thinkvision:"))
}

/// Canonical arguments (`--preset day`, `--input dp`, `--step brightness=+5`, `--get all`, `--help`); None when not
/// expressible.
pub fn format(command: &CliCommand) -> Option<Vec<String>> {
    let args = |verb: &str, value: String| Some(vec![verb.to_string(), value]);
    match *command {
        CliCommand::Show => Some(Vec::new()),
        CliCommand::Preset { night } => args("--preset", if night { "night" } else { "day" }.into()),
        CliCommand::Input(code) => INPUTS.iter().find(|(_, c)| *c == code).and_then(|(n, _)| args("--input", n.to_string())),
        CliCommand::Step { code, delta } if (-MAX_STEP..=MAX_STEP).contains(&delta) => {
            let name = STEPS.iter().find(|(_, c)| *c == code)?.0;
            args("--step", format!("{name}={}{}", if delta < 0 { "-" } else { "+" }, delta.abs()))
        }
        CliCommand::Step { .. } => None,
        CliCommand::Get(target) => TARGETS.iter().find(|(_, t)| *t == target).and_then(|(n, _)| args("--get", n.to_string())),
        CliCommand::List => Some(vec!["--list".into()]),
        CliCommand::Help => Some(vec!["--help".into()]),
        CliCommand::Version => Some(vec!["--version".into()]),
    }
}

/// The process exit code (PowerToys' CliExitCodes): 0 OK, 1 not found, 2 out of range (also a bad argument,
/// [`EXIT_USAGE`]), 4 unsupported, 5 hardware (not answering, asleep, safe mode), 8 timed out. `kind` is the result,
/// None when none arrived in time; `status_found` is false when the last status said no monitor is attached, which
/// turns a missing result into 1.
pub fn exit_code(kind: Option<ResultKind>, status_found: bool) -> i32 {
    match kind {
        Some(ResultKind::Ok) => 0,
        Some(ResultKind::NotFound) => 1,
        Some(ResultKind::OutOfRange) => 2,
        Some(ResultKind::Unsupported | ResultKind::Refused | ResultKind::Kept) => 4,
        Some(ResultKind::NotResponding | ResultKind::Asleep | ResultKind::SafeMode) => 5,
        None if !status_found => 1,
        None => 8,
    }
}

/// The exit code of a verb run on several displays: 0 only when every one succeeded, else the first non-zero code.
pub fn combined_exit_code(codes: &[i32]) -> i32 {
    codes.iter().copied().find(|&code| code != 0).unwrap_or(0)
}

/// Usage text for `--help`.
pub fn help() -> &'static str {
    "\
ThinkVision Control

Usage: thinkvision-control [verb] [--display <name>|all] [--json] [--startup]

Verbs (the first one counts):
  --preset day|night                 Apply the Day or Night preset
  --input hdmi|dp|usbc|this          Switch the input (this = this PC's input)
  --step brightness|contrast=+N|-N   Change brightness or contrast by N (up to 100)
  --get brightness|contrast|input|colour-mode|all
                                     Print current values
  --list                             Print the displays attached to this PC
  --help, -h, /?                     Show this text
  --version, -V                      Print the version
  (none)                             Open the window

Flags:
  --display <name>|all
              Which display: its name or id, part of its name, or its brand
              (lenovo, dell, ...), as long as only one display matches; without
              it, the one chosen in the app. A laptop's own screen has only brightness
  --json      Print the result as JSON
  --startup   Start in the tray without a window

Exit codes: 0 OK, 1 monitor not found, 2 bad argument or value out of range,
            4 not supported, 5 monitor not answering (or asleep, or safe mode),
            8 timed out.
When the app is already open, it runs the verb and this command prints its
result and exits with its code.

Links (thinkvision://):
  thinkvision://open
  thinkvision://preset/day             thinkvision://preset/night
  thinkvision://input/hdmi             (also dp, usbc, this)
  thinkvision://step/brightness/+10    thinkvision://step/contrast/-5
  thinkvision://get/all
"
}

/// The accepted values of an option, for error messages.
fn choices(verb: &str) -> &'static str {
    match verb {
        "preset" => "day, night",
        "input" => "hdmi, dp, usbc, this",
        "display" => "a display name or all",
        "get" => "brightness, contrast, input, colour-mode, all",
        _ => "brightness=+N or contrast=-N",
    }
}

/// `value` may be in any case.
fn parse_verb(name: &str, value: &str) -> Result<CliCommand, String> {
    let lower = value.to_lowercase();
    let (command, what) = match name {
        "preset" => match lower.as_str() {
            "day" => (Some(CliCommand::Preset { night: false }), ""),
            "night" => (Some(CliCommand::Preset { night: true }), ""),
            _ => (None, "a preset"),
        },
        "input" => (INPUTS.iter().find(|(n, _)| *n == lower).map(|(_, c)| CliCommand::Input(*c)), "an input"),
        "get" => (TARGETS.iter().find(|(n, _)| *n == lower).map(|(_, t)| CliCommand::Get(*t)), "something --get can read"),
        _ => return parse_step(&lower),
    };
    command.ok_or_else(|| format!("'{value}' is not {what} ({})", choices(name)))
}

fn parse_step(value: &str) -> Result<CliCommand, String> {
    let Some((target, delta)) = value.split_once('=') else {
        return Err(format!("'{value}' is not a step ({})", choices("step")));
    };
    let Some(code) = STEPS.iter().find(|(n, _)| *n == target).map(|(_, c)| *c) else {
        return Err(format!("'{target}' can't be stepped (brightness, contrast)"));
    };
    let delta: i32 = delta.parse().map_err(|_| format!("'{delta}' is not a number like +5 or -5"))?;
    if !(-MAX_STEP..=MAX_STEP).contains(&delta) {
        return Err(format!("step {delta:+} is out of range (-{MAX_STEP} to +{MAX_STEP})"));
    }
    Ok(CliCommand::Step { code, delta })
}
