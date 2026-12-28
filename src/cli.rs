//! Command-line dispatch.
//!
//! Every one-shot command the binary understands is listed here, in the order
//! `main` tries them. Startup continues only when no entry claims the
//! arguments, so a new flag is one row in this table instead of another
//! anonymous `module::cli::run(&args);` line in `main`.
//!
//! `--help` prints the rows that are not marked `hidden`, so the usage text
//! cannot drift from the flags the binary accepts, and flags the bar spawns for
//! itself do not clutter what a user reads.

/// How a command gives control back.
enum Run {
    /// Exits (or blocks) when its flags match; returning means "not mine", so
    /// startup continues with the next entry.
    Terminal(fn(&[String])),
    /// Reports whether it handled the arguments.
    Checks(fn(&[String]) -> bool),
}

pub(crate) struct Command {
    /// Identifies the row: logged when a returning command (`Run::Checks`)
    /// claims the arguments, and printed by `--help`.
    pub(crate) name: &'static str,
    /// The flags this entry owns, as `--help` shows them. The command itself
    /// still decides whether the arguments are its own.
    pub(crate) flags: &'static str,
    /// Flags the bar spawns for its own children, which a user has no reason
    /// to type. They still dispatch; they are just left out of `--help`.
    hidden: bool,
    run: Run,
}

/// Order matters: each command matches its own flags and exits, so the table
/// is also the order the bar has always tried them in.
const COMMANDS: &[Command] = &[
    Command {
        name: "help",
        flags: "--help, -h",
        hidden: false,
        run: Run::Checks(help),
    },
    Command {
        name: "version",
        flags: "--version, -V",
        hidden: false,
        run: Run::Checks(version),
    },
    Command {
        name: "bar cover",
        flags: "--bar-cover <png> <marker> <pid> <height> <output>",
        hidden: true,
        run: Run::Checks(moonbeauty::bar::cover::run_cli),
    },
    Command {
        name: "clipboard ingest",
        flags: "--clipboard-ingest",
        hidden: true,
        run: Run::Terminal(moonbeauty::overlays::clipboard::cli::run),
    },
    Command {
        name: "email test",
        flags: "--test-email",
        hidden: true,
        run: Run::Terminal(crate::debug::email::run),
    },
    Command {
        name: "lockscreen",
        flags: "--lockscreen",
        hidden: false,
        run: Run::Terminal(moonbeauty::overlays::lockscreen::cli::run),
    },
    Command {
        name: "magnifier",
        flags: "--magnifier [on|off|toggle|reset|factor <1-8>|radius <32-1000>]",
        hidden: false,
        run: Run::Terminal(moonbeauty::libraries::magnifier::run),
    },
    Command {
        name: "notify app",
        flags: "--notify-app <app> <summary> [body]",
        hidden: true,
        run: Run::Terminal(moonbeauty::overlays::notifications::cli::run),
    },
    Command {
        name: "notifications",
        flags:
            "--notify <summary> [body], --activate-latest-notif, --dismiss-notif, --notif-history",
        hidden: false,
        run: Run::Terminal(moonbeauty::overlays::notifications::cli::run),
    },
    Command {
        name: "music",
        // Also owns `--audio-daemon`, which only the bar spawns.
        flags: "--music-cycle, --music-next, --music-previous, --music-play-pause",
        hidden: false,
        run: Run::Terminal(moonbeauty::libraries::backend::music::cli::run),
    },
    Command {
        name: "restart bar",
        flags: "--restart-bar",
        hidden: false,
        run: Run::Terminal(moonbeauty::app::restart::run),
    },
    Command {
        name: "overlays",
        flags: "--toggle <overlay>, --<overlay>",
        hidden: false,
        run: Run::Terminal(moonbeauty::libraries::ipc::cli::run),
    },
    Command {
        name: "screenshot fragment",
        flags: "--freeze-fragment <output> <gx> <gy> <png> <state>",
        hidden: true,
        run: Run::Terminal(moonbeauty::overlays::screenshot::cli::run_fragment),
    },
    Command {
        name: "screenshot",
        flags: "--screenshot",
        hidden: false,
        run: Run::Terminal(moonbeauty::overlays::screenshot::cli::run_orchestrator),
    },
    Command {
        name: "transfer status",
        flags: "--transfer-status <wormhole> [pid]",
        hidden: true,
        run: Run::Terminal(moonbeauty::libraries::transfer_status::run),
    },
    Command {
        name: "tray menu",
        flags: "--tray-context-menu <json> <bus> <menu> <w> <h>",
        hidden: true,
        run: Run::Terminal(moonbeauty::bar::tray::cli::run),
    },
    Command {
        name: "askpass",
        flags: "--askpass [prompt], --askpass-out <path> [prompt]",
        hidden: true,
        run: Run::Terminal(moonbeauty::overlays::askpass::run_cli),
    },
];

/// `--help` / `-h`. A bare `-h` only counts on its own, so it cannot be
/// swallowed out of an askpass prompt.
fn help(args: &[String]) -> bool {
    let requested = args.iter().any(|arg| arg == "--help") || (args.len() == 2 && args[1] == "-h");
    if requested {
        print!("{}", help_text());
    }
    requested
}

/// `--version` / `-V`. Matching `help`, a bare `-V` only counts on its own so
/// it cannot be swallowed out of an askpass prompt.
fn version(args: &[String]) -> bool {
    let requested =
        args.iter().any(|arg| arg == "--version") || (args.len() == 2 && args[1] == "-V");
    if requested {
        println!("moonbeauty {}", env!("CARGO_PKG_VERSION"));
    }
    requested
}

fn help_text() -> String {
    let shown = || COMMANDS.iter().filter(|command| !command.hidden);
    let width = shown().map(|c| c.name.len()).max().unwrap_or(0);
    let mut out = String::from(
        "moonbeauty - status bar for Wayland\n\n\
         Usage: moonbeauty [command]\n\n\
         With no command the bar starts. Otherwise the first matching command\n\
         runs and exits:\n\n",
    );
    for command in shown() {
        out.push_str(&format!(
            "  {:<width$}  {}\n",
            command.name,
            command.flags,
            width = width
        ));
    }
    out.push_str("\nOverlays for `--toggle <overlay>` and `--<overlay>`:\n  ");
    out.push_str(&moonbeauty::libraries::ipc::toggle_target_lines());
    out.push_str("\n\nDiagnostics: --debug (or MBS_DEBUG=1) logs start-up to stderr.\n");
    out
}

/// `--overlay <name>` is how the bar spawns an overlay child, and `--ipc
/// <name>` is accepted for the same job. Someone typing either form by hand
/// gets the list of overlays instead of silently starting a second bar.
pub fn validate_overlay_target(args: &[String]) {
    let Some(index) = args
        .iter()
        .position(|arg| arg == "--overlay" || arg == "--ipc")
    else {
        return;
    };
    let target = args.get(index + 1).map(String::as_str).unwrap_or_default();
    if moonbeauty::libraries::ipc::OverlayTarget::from_str(target).is_some() {
        return;
    }
    eprintln!(
        "[overlay] {}\navailable overlays:\n  {}",
        if target.is_empty() {
            "missing overlay name".to_string()
        } else {
            format!("unknown target: {target}")
        },
        moonbeauty::libraries::ipc::toggle_target_lines()
    );
    std::process::exit(2);
}

/// Try every command in turn.
///
/// Returns the command that handled the arguments, or `None` when this
/// process should start the GUI.
pub fn dispatch(args: &[String]) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.claims(args))
}

impl Command {
    /// Whether this row owns the arguments. A terminal handler runs here and
    /// returns only after deciding the args are not its; nothing it can do
    /// claims them, so it never reports a match.
    fn claims(&self, args: &[String]) -> bool {
        match self.run {
            Run::Checks(run) => run(args),
            Run::Terminal(run) => {
                run(args);
                false
            }
        }
    }
}
