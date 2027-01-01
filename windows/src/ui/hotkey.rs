//! System-wide key that toggles mute while another window has the focus.
use super::text::Text;
use native_windows_gui as nwg;
use winapi::um::winuser::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_PAUSE, VK_SCROLL,
};

const ID: i32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MuteKey {
    Off,
    #[default]
    CtrlAltM,
    Pause,
    ScrollLock,
}
impl MuteKey {
    pub const ALL: [Self; 4] = [Self::Off, Self::CtrlAltM, Self::Pause, Self::ScrollLock];
    /// Stored in the registry, so these must not change.
    pub fn tag(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::CtrlAltM => "ctrl+alt+m",
            Self::Pause => "pause",
            Self::ScrollLock => "scroll-lock",
        }
    }
    pub fn from_tag(tag: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|v| v.tag() == tag)
            .unwrap_or_default()
    }
    pub fn name(self, t: &Text) -> &'static str {
        match self {
            Self::Off => t.key_off,
            Self::CtrlAltM => "Ctrl + Alt + M",
            Self::Pause => "Pause",
            Self::ScrollLock => "Scroll Lock",
        }
    }
    /// Replaces the previous key. Fails when another program already owns this one.
    pub fn register(self, window: nwg::ControlHandle) -> bool {
        let Some(hwnd) = window.hwnd() else {
            return false;
        };
        let (modifiers, key) = match self {
            Self::Off => (0, 0),
            Self::CtrlAltM => (MOD_CONTROL | MOD_ALT, i32::from(b'M')),
            Self::Pause => (0, VK_PAUSE),
            Self::ScrollLock => (0, VK_SCROLL),
        };
        unsafe {
            UnregisterHotKey(hwnd, ID);
            self == Self::Off
                || RegisterHotKey(hwnd, ID, (modifiers | MOD_NOREPEAT) as u32, key as u32) != 0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stored_tags_round_trip() {
        for key in MuteKey::ALL {
            assert_eq!(MuteKey::from_tag(key.tag()), key);
        }
        assert_eq!(MuteKey::from_tag("?"), MuteKey::CtrlAltM);
    }
}
