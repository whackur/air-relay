//! Background jobs behind the window: LAN search and one audio session.
use super::{notice::Notice, wave::Wave};
use air_relay::{
    audio::{self, Controls, Level},
    discovery, Problem,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

const CLIP_NOTICE: Duration = Duration::from_secs(1);

type Found = Result<discovery::Results, Problem>;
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
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(Problem::SearchFailed)),
        }
    }
}
impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

enum Update {
    Live { at: Instant, address_saved: bool },
    Done(Notice),
}
pub struct Peak {
    pub db: f32,
    pub clipping: bool,
}
/// What changed since the last poll; `None` leaves the shown value as it is.
#[derive(Default)]
pub struct Progress {
    pub live: Option<Notice>,
    pub clock: Option<String>,
    pub peak: Option<Peak>,
    pub ended: Option<Notice>,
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
            let live = |address_saved| {
                let _ = tx.send(Update::Live {
                    at: Instant::now(),
                    address_saved,
                });
            };
            let result = air_relay::receive(&addr, &code, flag.clone(), live, render);
            let ended = match result {
                Err(e) if !flag.load(Ordering::Relaxed) => Notice::failure(&*e),
                _ => Notice::Disconnected,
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
                Ok(Update::Live { at, address_saved }) => {
                    self.started = Some(at);
                    if !self.stopping() {
                        progress.live = Some(Notice::Live { address_saved });
                    }
                }
                Ok(Update::Done(ended)) => {
                    progress.ended = Some(ended);
                    return progress;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    progress.ended = Some(Notice::WorkerStopped);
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
    fn levels(&mut self, wave: &mut Wave) -> Option<Peak> {
        let mut peak = None::<f32>;
        while let Ok(level) = self.meter.pop() {
            wave.push(level);
            peak = Some(peak.map_or(level.dbfs(), |db| db.max(level.dbfs())));
            if level.clipped {
                self.clipped = Some(Instant::now());
            }
        }
        Some(Peak {
            db: peak?,
            clipping: self.clipped.is_some_and(|t| t.elapsed() < CLIP_NOTICE),
        })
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
