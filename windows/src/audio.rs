//! PCM queue, output gain and level metering.
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
};

pub const SAMPLE_RATE: u32 = 48_000;
pub const DEFAULT_VOLUME_PERCENT: usize = 100;
pub const MAX_VOLUME_PERCENT: usize = 200;
/// One 20 ms network frame of mono samples.
const FRAME_SAMPLES: usize = SAMPLE_RATE as usize / 50;
pub(crate) const FRAME_BYTES: usize = FRAME_SAMPLES * size_of::<i16>();
/// Playback starts, and resumes after running dry, once this much is queued.
const PREBUFFER: usize = 2 * FRAME_SAMPLES;
/// Beyond this delay the oldest samples are dropped down to `QUEUE_KEEP`.
const QUEUE_LIMIT: usize = 6 * FRAME_SAMPLES;
const QUEUE_KEEP: usize = 3 * FRAME_SAMPLES;
/// One waveform column per 5 ms.
const LEVEL_SAMPLES: usize = SAMPLE_RATE as usize / 200;
const LEVEL_QUEUE: usize = 512;

pub(crate) fn queue() -> VecDeque<f32> {
    VecDeque::with_capacity(QUEUE_LIMIT + 2 * FRAME_SAMPLES)
}

pub(crate) fn decode(frame: &[u8; FRAME_BYTES]) -> [f32; FRAME_SAMPLES] {
    let samples = frame.as_chunks::<2>().0;
    std::array::from_fn(|i| f32::from(i16::from_le_bytes(samples[i])) / 32768.0)
}

pub(crate) fn push(q: &mut VecDeque<f32>, samples: &[f32]) {
    q.extend(samples);
    if q.len() > QUEUE_LIMIT {
        q.drain(..q.len() - QUEUE_KEEP);
    }
}

pub struct Controls {
    percent: AtomicUsize,
    muted: AtomicBool,
    denoise: AtomicBool,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            percent: DEFAULT_VOLUME_PERCENT.into(),
            muted: false.into(),
            denoise: false.into(),
        }
    }
}
impl Controls {
    pub fn volume(&self, percent: usize) {
        self.percent
            .store(percent.min(MAX_VOLUME_PERCENT), Ordering::Relaxed);
    }
    pub fn denoise(&self, on: bool) {
        self.denoise.store(on, Ordering::Relaxed);
    }
    pub(crate) fn denoising(&self) -> bool {
        self.denoise.load(Ordering::Relaxed)
    }
    pub fn mute(&self, mute: bool) {
        self.muted.store(mute, Ordering::Relaxed);
    }
}
#[derive(Clone, Copy, Default)]
pub struct Level {
    pub min: f32,
    pub max: f32,
    pub clipped: bool,
}
impl Level {
    pub fn dbfs(self) -> f32 {
        20. * self.min.abs().max(self.max.abs()).log10()
    }
}
pub struct Render {
    controls: Arc<Controls>,
    ready: bool,
    writer: rtrb::Producer<Level>,
    level: Level,
    count: usize,
}
pub fn monitor(controls: Arc<Controls>) -> (Render, rtrb::Consumer<Level>) {
    let (writer, reader) = rtrb::RingBuffer::new(LEVEL_QUEUE);
    (
        Render {
            controls,
            ready: false,
            writer,
            level: Level::default(),
            count: 0,
        },
        reader,
    )
}
impl Render {
    pub(crate) fn controls(&self) -> Arc<Controls> {
        self.controls.clone()
    }
    pub(crate) fn fill(&mut self, data: &mut [f32], mut samples: Option<&mut VecDeque<f32>>) {
        let gain = if self.controls.muted.load(Ordering::Relaxed) {
            0.
        } else {
            self.controls.percent.load(Ordering::Relaxed) as f32 / 100.
        };
        self.ready |= samples.as_ref().is_some_and(|q| q.len() >= PREBUFFER);
        for frame in data.chunks_mut(2) {
            let input = if self.ready {
                samples.as_mut().and_then(|q| q.pop_front())
            } else {
                None
            };
            if input.is_none() && samples.is_some() {
                self.ready = false;
            }
            let amplified = input.unwrap_or_default() * gain;
            let x = amplified.clamp(-1., 1.);
            frame.fill(x);
            self.level.clipped |= amplified >= 32767. / 32768. || amplified <= -1.;
            if self.count == 0 {
                self.level.min = x;
                self.level.max = x;
            } else {
                self.level.min = self.level.min.min(x);
                self.level.max = self.level.max.max(x);
            }
            self.count += 1;
            if self.count == LEVEL_SAMPLES {
                let _ = self.writer.push(std::mem::take(&mut self.level));
                self.count = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_audio() {
        let mut q = VecDeque::new();
        for _ in 0..20 {
            push(&mut q, &[0.; FRAME_SAMPLES]);
        }
        assert!(q.len() <= QUEUE_LIMIT);
    }
    #[test]
    fn decodes_little_endian_pcm() {
        let mut frame = [0; FRAME_BYTES];
        frame[..4].copy_from_slice(&[0, 64, 0, 192]);
        assert_eq!(decode(&frame)[..3], [0.5, -0.5, 0.]);
    }
    #[test]
    fn output_tracks_gain_clip_and_mute() {
        let controls = Arc::new(Controls::default());
        let (mut render, mut meter) = monitor(controls.clone());
        let mut q = VecDeque::new();
        for _ in 0..1200 {
            push(&mut q, &[0.5, -0.75]);
        }
        let mut data = [0.; 480];
        render.fill(&mut data, Some(&mut q));
        assert_eq!(&data[..4], &[0.5, 0.5, -0.75, -0.75]);
        let level = meter.pop().unwrap();
        assert_eq!((level.min, level.max), (-0.75, 0.5));
        assert!((level.dbfs() + 2.499).abs() < 0.01);
        assert!(!level.clipped);
        controls.volume(250);
        render.fill(&mut data, Some(&mut q));
        assert_eq!(&data[..4], &[1., 1., -1., -1.]);
        assert!(meter.pop().unwrap().clipped);
        controls.mute(true);
        render.fill(&mut data, Some(&mut q));
        assert_eq!(data, [0.; 480]);
        assert_eq!(meter.pop().unwrap().dbfs(), f32::NEG_INFINITY);
        controls.volume(100);
        controls.mute(false);
        render.fill(&mut data, Some(&mut q));
        assert_eq!(data[0], 0.5);
        controls.volume(0);
        render.fill(&mut data, Some(&mut q));
        assert_eq!(data, [0.; 480]);
        assert_eq!(q.len(), 1200);
    }
    #[test]
    fn contention_outputs_silence_even_with_full_meter() {
        let (mut render, _meter) = monitor(Arc::default());
        let mut data = [1.; 480];
        for _ in 0..1000 {
            render.fill(&mut data, None);
        }
        assert_eq!(data, [0.; 480]);
    }
}
