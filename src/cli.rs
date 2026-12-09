//! Command-line dispatch.
//!
//! Every one-shot command the binary understands is listed here, in the order
//! `main` tries them. Startup continues only when no entry claims the
//! arguments, so a new flag is one row in this table instead of another
//! anonymous `module::cli::run(&args);` line in `main`.
//!
//! The table is also what `--help` prints, so a new row cannot go undocumented
//! and the usage text cannot drift from the flags the binary accepts.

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
    /// Exactly the flags this entry owns, as `--help` shows them. The command
    /// itself still decides whether the arguments are its own.
    pub(crate) flags: &'static str,
    run: Run,
}

/// Order matters: each command matches its own flags and exits, so the table
/// is also the order the bar has always tried them in.
const COMMANDS: &[Command] = &[
    Command {
        name: "help",
        flags: "--help, -h",
        run: Run::Checks(help),
    },
    Command {
        name: "bar cover",
        flags: "--bar-cover <png> <marker> <pid> <height> <output>",
        run: Run::Checks(moonbeauty::bar::cover::run_cli),
    },
    Command {
        name: "clipboard ingest",
        flags: "--clipboard-ingest",
        run: Run::Terminal(moonbeauty::overlays::clipboard::cli::run),
    },
    Command {
        name: "lock auth test",
        flags: "--test-lock-auth",
        run: Run::Terminal(crate::debug::lock_auth::run),
    },
    Command {
        name: "email test",
        flags: "--test-email",
        run: Run::Terminal(crate::debug::email::run),
    },
    Command {
        name: "lockscreen coordinator",
        flags: "--lockscreen",
        run: Run::Terminal(moonbeauty::overlays::lockscreen::cli::run),
    },
    Command {
        name: "notifications",
        flags: "--notify, --activate-latest-notif, --dismiss-notif, --notif-history",
        run: Run::Terminal(moonbeauty::overlays::notifications::cli::run),
    },
    Command {
        name: "music",
        flags: "--audio-daemon, --music-cycle, --music-next, --music-previous, --music-play-pause",
        run: Run::Terminal(moonbeauty::libraries::backend::music::cli::run),
    },
    Command {
        name: "restart bar",
        flags: "--restart-bar",
        run: Run::Terminal(crate::app::restart::run),
    },
    Command {
        name: "ipc",
        flags: "--toggle <overlay>, --<overlay>",
        run: Run::Terminal(moonbeauty::libraries::ipc::cli::run),
    },
    Command {
        name: "screenshot fragment",
        flags: "--freeze-fragment <output> <gx> <gy> <png> <state>",
        run: Run::Terminal(moonbeauty::overlays::screenshot::cli::run_fragment),
    },
    Command {
        name: "screenshot",
        flags: "--screenshot",
        run: Run::Terminal(moonbeauty::overlays::screenshot::cli::run_orchestrator),
    },
    Command {
        name: "tray menu",
        flags: "--tray-context-menu <json> <bus> <menu> <w> <h>",
        run: Run::Terminal(moonbeauty::bar::tray::cli::run),
    },
    Command {
        name: "askpass",
        flags: "--askpass [prompt], --askpass-out <path> [prompt]",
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

fn help_text() -> String {
    let width = COMMANDS.iter().map(|c| c.name.len()).max().unwrap_or(0);
    let mut out = String::from(
        "moonbeauty - status bar for Wayland\n\n\
         Usage: moonbeauty [command]\n\n\
         With no command the bar starts. Otherwise the first matching command\n\
         runs and exits:\n\n",
    );
    for command in COMMANDS {
        out.push_str(&format!(
            "  {:<width$}  {}\n",
            command.name,
            command.flags,
            width = width
        ));
    }
    out.push_str("\nDiagnostics: --debug (or MBS_DEBUG=1) logs start-up to stderr.\n");
    out
}

/// Try every command in turn.
///
/// Returns the command that handled the arguments, or `None` when this
/// process should start the GUI.
pub fn dispatch(args: &[String]) -> Option<&'static Command> {
    COMMANDS.iter().find_map(|command| match command.run {
        Run::Checks(run) => run(args).then_some(command),
        Run::Terminal(run) => {
            run(args);
            None
        }
    })
}
