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

/// Compact call form for [`libraries::style::shape_box::hex_box`]. Curly
/// braces keep the argument list on a few lines under rustfmt.
#[macro_export]
macro_rules! hex_box {
    ($content:expr, $bg:expr, $border:expr, $bw:expr, $cut:expr, $pad:expr, $width:expr, $height:expr $(,)?) => {
        hex_box($content, $bg, $border, $bw, $cut, $pad, $width, $height)
    };
}

/// Compact call form for [`libraries::style::shape_box::themed_hex_card`].
/// Curly braces keep the argument list on a few lines under rustfmt.
#[macro_export]
macro_rules! hex_card {
    ($win_w:expr, $win_h:expr, $cut:expr, $angle:expr, $theme:expr, $content:expr $(,)?) => {
        $crate::libraries::style::shape_box::themed_hex_card(
            $win_w, $win_h, $cut, $angle, $theme, $content,
        )
    };
}

/// Compact call form for an overlay text input with the shell font, caller
/// padding and the shared overlay style. With three arguments it uses the
/// shared overlay padding.
#[macro_export]
macro_rules! overlay_input {
    ($placeholder:expr, $value:expr, $theme:expr $(,)?) => {
        iced::widget::text_input($placeholder, $value)
            .font($crate::libraries::style::shell_font(
                iced::font::Weight::Normal,
            ))
            .padding($crate::libraries::style::overlay_input_padding($theme))
            .style($crate::libraries::style::overlay_input_style($theme))
    };
    ($placeholder:expr, $value:expr, $padding:expr, $theme:expr $(,)?) => {
        iced::widget::text_input($placeholder, $value)
            .font($crate::libraries::style::shell_font(
                iced::font::Weight::Normal,
            ))
            .padding($padding)
            .style($crate::libraries::style::overlay_input_style($theme))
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
