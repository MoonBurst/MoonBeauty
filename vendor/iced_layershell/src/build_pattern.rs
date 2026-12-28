
mod application;
mod daemon;

use iced_exdevtools::gen_attach;

gen_attach! {Action = LayershellCustomActionWithId}

#[doc = include_str!("./build_pattern/application.md")]
pub use application::application;

pub use application::SingleApplication;

#[doc = include_str!("./build_pattern/daemon.md")]
pub use daemon::daemon;

pub use daemon::Daemon;

use crate::actions::LayershellCustomActionWithId;
