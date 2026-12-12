#![allow(clippy::new_without_default)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::if_same_then_else)]
#![allow(clippy::field_reassign_with_default)]
#![allow(clippy::should_implement_trait)]

// The app layer used to be a submodule of the binary, which put the whole
// update loop out of reach of `cargo test --lib`. It lives here now, and this
// alias keeps the `moonbeauty::…` paths it already used resolving to this
// crate.
extern crate self as moonbeauty;

pub mod app;
pub mod bar;
pub mod libraries;
pub mod overlays;

pub use libraries::config::{Base16Palette, ShellSettings, ShellTheme};
pub use libraries::ipc::{send_client_command, IpcCommand, OverlayTarget};

/// Whether `MBS_DEBUG` was set when the shell first logged anything.
///
/// `--debug` is applied with `set_var` at the top of `main`, before any logging
/// happens, so the one-shot read is settled by the time this is first called;
/// caching it keeps the check off the per-frame paths that call [`dbg_log!`].
pub fn debug_enabled() -> bool {
    static DEBUG_ENABLED: ::std::sync::OnceLock<bool> = ::std::sync::OnceLock::new();
    *DEBUG_ENABLED.get_or_init(|| ::std::env::var_os("MBS_DEBUG").is_some())
}

/// Debug-only logging. No-ops unless `MBS_DEBUG` is set in the environment.
/// Use this for hot-path diagnostics that must not spam the journal every frame.
#[macro_export]
macro_rules! dbg_log {
    ($($arg:tt)*) => {
        if $crate::debug_enabled() {
            eprintln!($($arg)*);
        }
    };
}
