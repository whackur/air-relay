//! Keeps one running copy; a second launch brings the first one forward.
use std::ptr::null_mut;
use winapi::shared::{ntdef::HANDLE, winerror::ERROR_ALREADY_EXISTS};
use winapi::um::{
    errhandlingapi::GetLastError,
    synchapi::CreateMutexW,
    winuser::{
        AllowSetForegroundWindow, PostMessageW, RegisterWindowMessageW, ASFW_ANY, HWND_BROADCAST,
    },
};

/// Released by Windows when the process exits.
pub struct Instance(#[allow(dead_code)] HANDLE);

pub fn claim() -> Option<Instance> {
    let name = wide(r"Local\AirRelay.Instance");
    unsafe {
        let mutex = CreateMutexW(null_mut(), 0, name.as_ptr());
        (GetLastError() != ERROR_ALREADY_EXISTS).then_some(Instance(mutex))
    }
}

/// Broadcast because window titles are not unique; only Air Relay knows this message.
pub fn show_running() {
    unsafe {
        // Only the process the user just started may hand over the foreground.
        AllowSetForegroundWindow(ASFW_ANY);
        PostMessageW(HWND_BROADCAST, show_message(), 0, 0);
    }
}

pub fn show_message() -> u32 {
    message("AirRelay.Show")
}
/// Broadcast by Explorer when it restarts and has lost every tray icon.
pub fn taskbar_created() -> u32 {
    message("TaskbarCreated")
}
fn message(name: &str) -> u32 {
    unsafe { RegisterWindowMessageW(wide(name).as_ptr()) }
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
