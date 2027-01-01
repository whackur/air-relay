//! Short local history of connections, so that an interruption can be explained afterwards.
//! It holds times and reasons only, never addresses, codes or sound.
use air_relay::Memory;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
};
use winapi::um::sysinfoapi::GetLocalTime;

const FILE: &str = "connection.log";
const MAX_BYTES: u64 = 64 * 1024;

pub struct Log(Option<PathBuf>);
impl Log {
    pub fn new(memory: Option<&Memory>) -> Self {
        Self(memory.map(|m| m.path(FILE)))
    }
    /// A missing log must never disturb the connection, so failures are ignored.
    pub fn write(&self, event: &str) {
        let Some(path) = &self.0 else {
            return;
        };
        if fs::metadata(path).is_ok_and(|m| m.len() > MAX_BYTES) {
            let _ = fs::rename(path, path.with_extension("old.log"));
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{} {event}", now());
        }
    }
}

fn now() -> String {
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}
