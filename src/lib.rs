// The drawing and tooltip helpers take one parameter per value they place,
// and several of them need more than clippy's limit of seven.
#![allow(clippy::too_many_arguments)]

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

/// Let a message type pass through iced as "no layer-shell action".
#[macro_export]
macro_rules! no_layershell_action {
    ($t:ty) => {
        impl TryInto<iced_layershell::actions::LayershellCustomActionWithId> for $t {
            type Error = $t;
            fn try_into(
                self,
            ) -> Result<iced_layershell::actions::LayershellCustomActionWithId, Self::Error> {
                Err(self)
            }
        }
    };
}

/// Compact call form for [`libraries::style::shape_box::hex_button`]. Curly
/// braces keep the argument list on a few lines under rustfmt.
#[macro_export]
macro_rules! hex_btn {
    ($content:expr, $msg:expr, $bg:expr, $border:expr, $bw:expr, $cut:expr, $pad:expr, $width:expr $(,)?) => {
        hex_button($content, $msg, $bg, $border, $bw, $cut, $pad, $width)
    };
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
