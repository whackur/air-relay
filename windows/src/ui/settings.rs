//! Options stored for the current Windows user.
use super::{hotkey::MuteKey, text::Language};
use std::io;
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

/// Passed by the startup entry so that signing in does not open a window.
pub const TRAY_FLAG: &str = "--tray";
pub const NAME: &str = "Air Relay";
const OPTIONS: &str = r"Software\Air Relay";
const CLOSE_TO_TRAY: &str = "CloseToTray";
const NOISE_REMOVAL: &str = "NoiseRemoval";
const LANGUAGE: &str = "Language";
const MUTE_KEY: &str = "MuteKey";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Task Manager keeps its own switch here; an odd first byte means disabled.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

pub struct Settings {
    root: RegKey,
    command: String,
}
impl Settings {
    pub fn current() -> io::Result<Self> {
        Ok(Self {
            root: RegKey::predef(HKEY_CURRENT_USER),
            command: format!("\"{}\" {TRAY_FLAG}", std::env::current_exe()?.display()),
        })
    }

    pub fn language(&self) -> Language {
        self.tag(LANGUAGE)
            .map_or_else(Language::default, |tag| Language::from_tag(&tag))
    }
    pub fn set_language(&self, language: Language) -> io::Result<()> {
        self.set_tag(LANGUAGE, language.tag())
    }
    pub fn mute_key(&self) -> MuteKey {
        self.tag(MUTE_KEY)
            .map_or_else(MuteKey::default, |tag| MuteKey::from_tag(&tag))
    }
    pub fn set_mute_key(&self, key: MuteKey) -> io::Result<()> {
        self.set_tag(MUTE_KEY, key.tag())
    }
    fn tag(&self, name: &str) -> Option<String> {
        let key = self.root.open_subkey(OPTIONS).ok()?;
        key.get_value(name).ok()
    }
    fn set_tag(&self, name: &str, tag: &str) -> io::Result<()> {
        let (key, _) = self.root.create_subkey(OPTIONS)?;
        key.set_value(name, &tag)
    }

    pub fn close_to_tray(&self) -> bool {
        self.flag(CLOSE_TO_TRAY)
    }
    pub fn set_close_to_tray(&self, on: bool) -> io::Result<()> {
        self.set_flag(CLOSE_TO_TRAY, on)
    }
    pub fn noise_removal(&self) -> bool {
        self.flag(NOISE_REMOVAL)
    }
    pub fn set_noise_removal(&self, on: bool) -> io::Result<()> {
        self.set_flag(NOISE_REMOVAL, on)
    }
    fn flag(&self, name: &str) -> bool {
        self.root
            .open_subkey(OPTIONS)
            .and_then(|key| key.get_value::<u32, _>(name))
            .is_ok_and(|v| v != 0)
    }
    fn set_flag(&self, name: &str, on: bool) -> io::Result<()> {
        let (key, _) = self.root.create_subkey(OPTIONS)?;
        key.set_value(name, &u32::from(on))
    }

    /// Whether Windows will really start this copy of the program.
    pub fn autostart(&self) -> bool {
        let registered = self
            .root
            .open_subkey(RUN)
            .and_then(|key| key.get_value::<String, _>(NAME))
            .is_ok_and(|v| v.eq_ignore_ascii_case(&self.command));
        let blocked = self
            .root
            .open_subkey(APPROVED)
            .and_then(|key| key.get_raw_value(NAME))
            .is_ok_and(|v| v.bytes.first().is_some_and(|b| b & 1 == 1));
        registered && !blocked
    }
    pub fn set_autostart(&self, on: bool) -> io::Result<()> {
        let (run, _) = self.root.create_subkey(RUN)?;
        if on {
            let (approved, _) = self.root.create_subkey(APPROVED)?;
            ignore_missing(approved.delete_value(NAME))?;
            run.set_value(NAME, &self.command)
        } else {
            ignore_missing(run.delete_value(NAME))
        }
    }
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use winreg::{enums::RegType, RegValue};

    /// A private registry branch, removed on drop.
    pub struct Sandbox(String);
    impl Sandbox {
        pub fn new(name: &str) -> Self {
            Self(format!(
                r"Software\Air Relay Test {name} {}",
                std::process::id()
            ))
        }
        pub fn settings(&self) -> Settings {
            let (root, _) = RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey(&self.0)
                .unwrap();
            Settings {
                root,
                command: format!(r#""C:\Air Relay\AirRelay.exe" {TRAY_FLAG}"#),
            }
        }
    }
    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.0);
        }
    }

    #[test]
    fn options_are_off_until_enabled() {
        let sandbox = Sandbox::new("options");
        let s = sandbox.settings();
        assert!(!s.close_to_tray() && !s.noise_removal() && !s.autostart());
        s.set_autostart(false).unwrap();
        for on in [true, false] {
            s.set_close_to_tray(on).unwrap();
            s.set_noise_removal(on).unwrap();
            s.set_autostart(on).unwrap();
            assert_eq!((s.close_to_tray(), s.autostart()), (on, on));
        }
    }
    #[test]
    fn choices_are_remembered() {
        let sandbox = Sandbox::new("language");
        let s = sandbox.settings();
        assert_eq!(s.language(), Language::System);
        s.set_language(Language::Japanese).unwrap();
        assert_eq!(sandbox.settings().language(), Language::Japanese);
        assert_eq!(s.mute_key(), MuteKey::CtrlAltM);
        s.set_mute_key(MuteKey::Off).unwrap();
        assert_eq!(sandbox.settings().mute_key(), MuteKey::Off);
    }
    #[test]
    fn autostart_follows_task_manager_and_the_program_path() {
        let sandbox = Sandbox::new("autostart");
        let mut s = sandbox.settings();
        s.set_autostart(true).unwrap();
        let (approved, _) = s.root.create_subkey(APPROVED).unwrap();
        for (first, enabled) in [(3, false), (2, true)] {
            let value = RegValue {
                bytes: vec![first, 0, 0, 0].into(),
                vtype: RegType::REG_BINARY,
            };
            approved.set_raw_value(NAME, &value).unwrap();
            assert_eq!(s.autostart(), enabled);
            s.set_autostart(true).unwrap();
            assert!(s.autostart());
        }
        s.command = "moved".into();
        assert!(!s.autostart());
    }
}
