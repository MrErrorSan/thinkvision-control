//! CommandLineTests, and the wire format a forwarded command line travels in.

use crate::cli::{
    combined_exit_code, exit_code, format, help, parse, parse_url, usage_error, version_line, CliCommand, GetTarget, Parsed,
    EXIT_USAGE,
};
use crate::result::ResultKind;
use crate::wire::{decode_reply, decode_request, encode_reply, encode_request, Reply, MAX_LINE};

fn command(args: &[&str]) -> CliCommand {
    parse(args).unwrap().command
}

fn error(args: &[&str]) -> String {
    parse(args).unwrap_err().message
}

#[test]
fn format_round_trips_through_parse() {
    let commands = [
        CliCommand::Preset { night: false }, CliCommand::Preset { night: true },
        CliCommand::Input(Some(0x11)), CliCommand::Input(Some(0x0F)), CliCommand::Input(Some(0x31)), CliCommand::Input(None),
        CliCommand::Step { code: 0x10, delta: 5 }, CliCommand::Step { code: 0x12, delta: -5 },
        CliCommand::Get(GetTarget::Brightness), CliCommand::Get(GetTarget::Contrast), CliCommand::Get(GetTarget::Input),
        CliCommand::Get(GetTarget::ColourMode), CliCommand::Get(GetTarget::All), CliCommand::Help, CliCommand::List,
        CliCommand::Version,
    ];
    for c in commands {
        assert_eq!(parse(&format(&c).unwrap()).unwrap().command, c, "{c:?}");
    }
}

#[test]
fn canonical_format() {
    assert_eq!(format(&CliCommand::Input(Some(0x0F))).unwrap(), ["--input", "dp"]);
    assert_eq!(format(&CliCommand::Input(None)).unwrap(), ["--input", "this"]);
    assert_eq!(format(&CliCommand::Step { code: 0x10, delta: 5 }).unwrap(), ["--step", "brightness=+5"]);
    assert_eq!(format(&CliCommand::Step { code: 0x12, delta: 0 }).unwrap(), ["--step", "contrast=+0"]);
    assert_eq!(format(&CliCommand::Show).unwrap(), Vec::<String>::new());
    assert!(format(&CliCommand::Step { code: 0x10, delta: 500 }).is_none());
    assert!(format(&CliCommand::Input(Some(0x99))).is_none());
}

#[test]
fn accepts_both_value_forms_case_insensitively() {
    assert_eq!(command(&["--preset=NIGHT"]), CliCommand::Preset { night: true });
    assert_eq!(command(&["--preset", "night"]), CliCommand::Preset { night: true });
    assert_eq!(command(&["--INPUT", "USB-C"]), CliCommand::Input(Some(0x31)));
    assert_eq!(command(&["--input=displayport"]), CliCommand::Input(Some(0x0F)));
    assert_eq!(command(&["--step", "contrast=-7"]), CliCommand::Step { code: 0x12, delta: -7 });
    assert_eq!(command(&["--step=brightness=3"]), CliCommand::Step { code: 0x10, delta: 3 });
}

#[test]
fn no_arguments_show_the_window() {
    assert_eq!(command(&[]), CliCommand::Show);
}

/// A typo must never open the window or act: one line saying what is wrong, a hint, exit 2.
#[test]
fn a_bad_verb_value_option_or_stray_argument_is_a_usage_error() {
    let cases: [&[&str]; 14] = [&["--bogus"], &["--preset", "noon"], &["--step", "brightness=+500"], &["--preset"],
        &["--step", "volume=+5"], &["--step", "brightness=five"], &["--step", "brightness"], &["preset", "day"],
        &["--get", "bogus"], &["--input", "vga"], &["-x"], &["--json=yes"], &["--list=all"], &["--display", "hp"]];
    for args in cases {
        assert!(parse(args).is_err(), "{args:?}");
    }
    assert_eq!(error(&["--get", "bogus"]), "'bogus' is not something --get can read (brightness, contrast, input, colour-mode, all)");
    assert_eq!(error(&["--bogus", "--input", "hdmi"]), "unknown option '--bogus'");
    assert_eq!(error(&["--preset", "day", "stray"]), "unexpected argument 'stray'");
    assert_eq!(error(&["--step", "brightness=+500"]), "step +500 is out of range (-100 to +100)");
    let e = parse(&["--preset", "noon"]).unwrap_err();
    assert_eq!(usage_error(&e), "'noon' is not a preset (day, night)\nRun with --help for usage.");
    assert_eq!(EXIT_USAGE, 2);
}

#[test]
fn first_verb_wins_and_a_bad_later_one_still_fails() {
    assert_eq!(command(&["--preset", "day", "--input", "hdmi"]), CliCommand::Preset { night: false });
    assert!(parse(&["--preset", "day", "--input", "vga"]).is_err());
}

#[test]
fn version_parses_and_names_the_app() {
    assert_eq!(command(&["--version"]), CliCommand::Version);
    assert_eq!(command(&["-V"]), CliCommand::Version);
    assert_eq!(command(&["--VERSION", "--display", "hp"]), CliCommand::Version);
    assert_eq!(command(&["--version", "--help"]), CliCommand::Help);
    assert!(parse(&["--version", "--bogus"]).is_err());
    assert_eq!(version_line(), format!("ThinkVision Control {}", env!("CARGO_PKG_VERSION")));
}

#[test]
fn startup_flag_combines_with_a_command() {
    assert_eq!(parse(&["--startup", "--input", "usb-c"]).unwrap(),
        Parsed { command: CliCommand::Input(Some(0x31)), startup: true, json: false, display: None });
    assert_eq!(parse(&["--startup"]).unwrap(), Parsed { command: CliCommand::Show, startup: true, json: false, display: None });
}

#[test]
fn get_reads_each_target() {
    assert_eq!(command(&["--get", "brightness"]), CliCommand::Get(GetTarget::Brightness));
    assert_eq!(command(&["--GET=Contrast"]), CliCommand::Get(GetTarget::Contrast));
    assert_eq!(command(&["--get", "input"]), CliCommand::Get(GetTarget::Input));
    assert_eq!(command(&["--get", "colour-mode"]), CliCommand::Get(GetTarget::ColourMode));
    assert_eq!(command(&["--get", "color-mode"]), CliCommand::Get(GetTarget::ColourMode));
    assert_eq!(command(&["--get=all"]), CliCommand::Get(GetTarget::All));
    assert_eq!(format(&CliCommand::Get(GetTarget::ColourMode)).unwrap(), ["--get", "colour-mode"]);
}

#[test]
fn malformed_get_fails_and_first_verb_still_wins() {
    assert_eq!(error(&["--get"]), "'--get' needs a value (brightness, contrast, input, colour-mode, all)");
    assert!(parse(&["--get", "volume"]).is_err());
    assert!(parse(&["--get", "--json"]).is_err());
    assert_eq!(command(&["--get", "all", "--preset", "day"]), CliCommand::Get(GetTarget::All));
    assert_eq!(command(&["--preset", "day", "--get", "all"]), CliCommand::Preset { night: false });
}

#[test]
fn json_combines_with_any_verb() {
    assert_eq!(parse(&["--get", "all", "--json"]).unwrap(),
        Parsed { command: CliCommand::Get(GetTarget::All), startup: false, json: true, display: None });
    assert_eq!(parse(&["--JSON", "--preset=night"]).unwrap(),
        Parsed { command: CliCommand::Preset { night: true }, startup: false, json: true, display: None });
    assert_eq!(parse(&["--json"]).unwrap(), Parsed { command: CliCommand::Show, startup: false, json: true, display: None });
    assert!(!parse(&["--input", "dp"]).unwrap().json);
}

#[test]
fn help_wins_wherever_it_appears() {
    for args in [&["--help"][..], &["-h"], &["/?"], &["--HELP"], &["--preset", "day", "--help"], &["--preset", "noon", "-h"]] {
        assert_eq!(command(args), CliCommand::Help, "{args:?}");
    }
    assert!(parse(&["--help", "--json"]).unwrap().json);
    let text = help();
    for needle in ["--preset", "--input", "--step", "--get", "--json", "--version", "thinkvision://", "Exit codes",
        "2 bad argument"] {
        assert!(text.contains(needle), "{needle}");
    }
}

#[test]
fn urls_parse_case_insensitively_with_either_form() {
    let cases = [
        ("thinkvision://open", CliCommand::Show),
        ("thinkvision://", CliCommand::Show),
        ("thinkvision://preset/day", CliCommand::Preset { night: false }),
        ("ThinkVision://Preset/Night/", CliCommand::Preset { night: true }),
        ("thinkvision:preset/night", CliCommand::Preset { night: true }),
        ("thinkvision://input/hdmi", CliCommand::Input(Some(0x11))),
        ("thinkvision://input/dp", CliCommand::Input(Some(0x0F))),
        ("thinkvision://input/displayport", CliCommand::Input(Some(0x0F))),
        ("thinkvision://input/usbc", CliCommand::Input(Some(0x31))),
        ("thinkvision://input/USB-C", CliCommand::Input(Some(0x31))),
        ("thinkvision://input/this", CliCommand::Input(None)),
        ("thinkvision://step/brightness/+5", CliCommand::Step { code: 0x10, delta: 5 }),
        ("thinkvision://step/contrast/-10/", CliCommand::Step { code: 0x12, delta: -10 }),
        ("thinkvision://step/brightness/%2B5", CliCommand::Step { code: 0x10, delta: 5 }),
        ("thinkvision://get/brightness", CliCommand::Get(GetTarget::Brightness)),
        ("thinkvision://get/color-mode", CliCommand::Get(GetTarget::ColourMode)),
        ("thinkvision:get/all", CliCommand::Get(GetTarget::All)),
    ];
    for (url, expected) in cases {
        assert_eq!(parse_url(url), Some(expected), "{url}");
    }
}

#[test]
fn bad_urls_are_none() {
    for url in ["thinkvision://preset/noon", "thinkvision://preset", "thinkvision://step/brightness/+500",
        "thinkvision://step/volume/+5", "thinkvision://get", "thinkvision://bogus", "thinkvision://preset/day/extra",
        "https://preset/day", "preset/day", "thinkvisio"] {
        assert_eq!(parse_url(url), None, "{url}");
    }
}

/// A link the OS hands over must fail like a typed argument, not open the window.
#[test]
fn a_malformed_link_is_a_usage_error() {
    assert_eq!(error(&["thinkvision://nonsense"]), "'thinkvision://nonsense' is not a known thinkvision: link");
    assert_eq!(error(&["thinkvision://preset/noon"]), "'noon' is not a preset (day, night)");
    assert_eq!(error(&["thinkvision://step/brightness/+500"]), "step +500 is out of range (-100 to +100)");
    assert!(parse(&["thinkvision://get"]).is_err());
}

#[test]
fn a_lone_url_argument_is_a_verb() {
    assert_eq!(command(&["thinkvision://preset/night"]), CliCommand::Preset { night: true });
    assert_eq!(command(&["THINKVISION:input/this"]), CliCommand::Input(None));
    assert_eq!(command(&["thinkvision://open"]), CliCommand::Show);
    assert_eq!(parse(&["--startup", "thinkvision://get/all", "--json"]).unwrap(),
        Parsed { command: CliCommand::Get(GetTarget::All), startup: true, json: true, display: None });
}

#[test]
fn exit_codes_follow_powertoys() {
    let cases = [(Some(ResultKind::Ok), 0), (Some(ResultKind::NotFound), 1), (Some(ResultKind::OutOfRange), 2),
        (Some(ResultKind::Unsupported), 4), (Some(ResultKind::Refused), 4), (Some(ResultKind::Kept), 4),
        (Some(ResultKind::NotResponding), 5), (Some(ResultKind::Asleep), 5), (Some(ResultKind::SafeMode), 5)];
    for (kind, code) in cases {
        assert_eq!(exit_code(kind, true), code, "{kind:?}");
    }
    assert_eq!(exit_code(None, true), 8);
    assert_eq!(exit_code(None, false), 1);
    assert_eq!(exit_code(Some(ResultKind::Ok), false), 0);
    assert_eq!(combined_exit_code(&[0, 5, 4]), 5);
    assert_eq!(combined_exit_code(&[0, 0]), 0);
}

#[test]
fn display_flag_and_list() {
    let p = parse(&["--display", "HP E243", "--step", "brightness=+5"]).unwrap();
    assert_eq!((p.command, p.display.as_deref()), (CliCommand::Step { code: 0x10, delta: 5 }, Some("HP E243")));
    let p = parse(&["--preset=night", "--display=all"]).unwrap();
    assert_eq!((p.command, p.display.as_deref()), (CliCommand::Preset { night: true }, Some("all")));
    // A forgotten name must be an error, not "every display".
    assert_eq!(error(&["--preset", "night", "--display"]), "'--display' needs a value (a display name or all)");
    assert_eq!(error(&["--display=", "--preset", "night"]), "'--display' needs a value (a display name or all)");
    assert_eq!(command(&["--list", "--json"]), CliCommand::List);
}

/// A verb handed to the open app must come back with its exit code and every line it printed.
#[test]
fn wire_requests_and_replies_round_trip() {
    let args = ["--get", "all", "with \"quotes\"\nand a newline"];
    assert_eq!(decode_request(&encode_request(&args)).unwrap(), args);
    assert!(!encode_request(&args).contains('\n'));
    assert_eq!(decode_request("--get\nall"), None);
    let reply = Reply { exit: 5, stdout: "brightness: 40\ncontrast: 70\n".into(), stderr: "P32p-20 isn't responding\n".into() };
    let line = encode_reply(&reply);
    assert!(!line.contains('\n'));
    assert_eq!(decode_reply(&line), Some(reply));
    assert_eq!(decode_reply("{\"exit\":2}"), Some(Reply { exit: 2, ..Reply::default() }));
    assert_eq!(decode_reply(""), None);
}

#[test]
fn wire_reply_fits_the_line_limit() {
    let reply = Reply { exit: 4, stdout: "\u{1}é".repeat(40_000), stderr: "x".repeat(10) };
    let line = encode_reply(&reply);
    assert!(line.len() < MAX_LINE, "{}", line.len());
    let back = decode_reply(&line).unwrap();
    assert_eq!((back.exit, back.stderr.as_str()), (4, "xxxxxxxxxx"));
    assert!(reply.stdout.starts_with(&back.stdout) && !back.stdout.is_empty());
}

#[test]
fn wire_busy_is_its_own_answer() {
    let busy = decode_reply(&encode_reply(&Reply::busy())).unwrap();
    assert!(busy.is_busy());
    assert!(!Reply::default().is_busy());
    assert!(![0, 1, 2, 4, 5, 8].contains(&busy.exit));
}
