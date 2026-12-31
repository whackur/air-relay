//! Background jobs behind the window: LAN search and one audio session.
use super::wave::Wave;
use air_relay::{
    audio::{self, Controls, Level},
    discovery, CodeRejected,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

const CLIP_NOTICE: Duration = Duration::from_secs(1);

type Found = Result<discovery::Results, &'static str>;
pub struct Search {
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Found>,
}
impl Search {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            let _ = tx.send(discovery::discover(&flag));
        });
        Self { cancel, rx }
    }
    pub fn result(&self) -> Option<Found> {
        match self.rx.try_recv() {
            Ok(found) => Some(found),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("자동 탐색 실패")),
        }
    }
}
impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub struct Ended {
    pub message: String,
    pub code_rejected: bool,
}
enum Update {
    Live(Instant, String),
    Done(Ended),
}
/// What changed since the last poll; `None` leaves the shown text as it is.
#[derive(Default)]
pub struct Progress {
    pub connected: bool,
    pub status: Option<String>,
    pub clock: Option<String>,
    pub peak: Option<String>,
    pub ended: Option<Ended>,
}
pub struct Session {
    stop: Arc<AtomicBool>,
    rx: mpsc::Receiver<Update>,
    meter: rtrb::Consumer<Level>,
    started: Option<Instant>,
    clipped: Option<Instant>,
    seconds: Option<u64>,
}
impl Session {
    pub fn start(addr: String, code: String, controls: Arc<Controls>) -> Self {
        let (render, meter) = audio::monitor(controls);
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::spawn(move || {
            let live = |msg: &str| {
                let _ = tx.send(Update::Live(Instant::now(), msg.to_owned()));
            };
            let result = air_relay::receive(&addr, &code, flag.clone(), live, render);
            let ended = match result {
                Err(e) if !flag.load(Ordering::Relaxed) => Ended {
                    message: format!("연결 종료  ·  {e}"),
                    code_rejected: e.is::<CodeRejected>(),
                },
                _ => Ended {
                    message: "연결을 끊었습니다.".into(),
                    code_rejected: false,
                },
            };
            let _ = tx.send(Update::Done(ended));
        });
        Self {
            stop,
            rx,
            meter,
            started: None,
            clipped: None,
            seconds: None,
        }
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
    fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    pub fn poll(&mut self, wave: &mut Wave) -> Progress {
        let mut progress = Progress::default();
        loop {
            match self.rx.try_recv() {
                Ok(Update::Live(now, msg)) => {
                    self.started = Some(now);
                    if !self.stopping() {
                        progress.connected = true;
                        progress.status = Some(msg);
                    }
                }
                Ok(Update::Done(ended)) => {
                    progress.ended = Some(ended);
                    return progress;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    progress.ended = Some(Ended {
                        message: "수신 작업이 중단되었습니다.".into(),
                        code_rejected: false,
                    });
                    return progress;
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        let Some(start) = self.started else {
            return progress;
        };
        let seconds = start.elapsed().as_secs();
        if self.seconds != Some(seconds) {
            self.seconds = Some(seconds);
            progress.clock = Some(elapsed(seconds));
        }
        progress.peak = self.levels(wave);
        progress
    }
    fn levels(&mut self, wave: &mut Wave) -> Option<String> {
        let mut peak = None::<f32>;
        while let Ok(level) = self.meter.pop() {
            wave.push(level);
            peak = Some(peak.map_or(level.dbfs(), |db| db.max(level.dbfs())));
            if level.clipped {
                self.clipped = Some(Instant::now());
            }
        }
        let db = peak?;
        let text = if db.is_finite() {
            format!("{db:.1}")
        } else {
            "−∞".into()
        };
        let clipping = self.clipped.is_some_and(|t| t.elapsed() < CLIP_NOTICE);
        let warning = if clipping { "  ·  클리핑" } else { "" };
        Some(format!("피크  {text} dBFS{warning}"))
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

fn elapsed(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duration_includes_hours() {
        assert_eq!(elapsed(3661), "01:01:01");
    }
}
