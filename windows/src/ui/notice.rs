//! The last thing worth telling the user, kept untranslated so that it follows a language change.
use super::text::{fill, Text};
use air_relay::Problem;
use std::error::Error;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Notice {
    #[default]
    None,
    Live {
        address_saved: bool,
    },
    Disconnecting,
    Disconnected,
    Failed(Problem),
    /// Reported by Windows or a library in its own words.
    Error(String),
    WorkerStopped,
    Forgotten,
    ForgetFailed,
    SettingsFailed,
    ReconnectFailed,
    KeyTaken,
}
impl Notice {
    pub fn failure(error: &(dyn Error + 'static)) -> Self {
        Problem::of(error).map_or_else(|| Self::Error(error.to_string()), Self::Failed)
    }
    pub fn text(&self, t: &Text) -> String {
        match self {
            Self::None => String::new(),
            Self::Live {
                address_saved: true,
            } => t.live.into(),
            Self::Live {
                address_saved: false,
            } => t.live_unsaved.into(),
            Self::Disconnecting => t.disconnecting.into(),
            Self::Disconnected => t.disconnected.into(),
            Self::Failed(problem) => fill(t.ended, t.problem(*problem)),
            Self::Error(message) => fill(t.ended, message),
            Self::WorkerStopped => t.worker_stopped.into(),
            Self::Forgotten => t.forgotten.into(),
            Self::ForgetFailed => t.forget_failed.into(),
            Self::SettingsFailed => t.settings_failed.into(),
            Self::ReconnectFailed => t.reconnect_failed.into(),
            Self::KeyTaken => t.key_taken.into(),
        }
    }
    /// Shown on the tray icon, where only the outcome of a connection matters.
    pub fn ended(&self) -> bool {
        matches!(
            self,
            Self::Disconnected
                | Self::Failed(_)
                | Self::Error(_)
                | Self::WorkerStopped
                | Self::ReconnectFailed
        )
    }
}
