//! Removes steady background noise from speech with the RNNoise model.
use nnnoiseless::DenoiseState;

/// RNNoise expects samples in the range of `i16`.
const SCALE: f32 = 32768.;

/// Created on first use, so that a disabled filter costs nothing and changes no sample.
#[derive(Default)]
pub struct NoiseFilter(Option<Box<DenoiseState<'static>>>);
impl NoiseFilter {
    /// Filters in place with a delay of 10 ms. `samples` must be 48 kHz mono in whole 10 ms blocks.
    pub fn apply(&mut self, samples: &mut [f32], enabled: bool) {
        if !enabled {
            // A later start must not reuse what it learned from old sound.
            self.0 = None;
            return;
        }
        let state = self.0.get_or_insert_with(DenoiseState::new);
        let (mut input, mut output) = (
            [0.; DenoiseState::FRAME_SIZE],
            [0.; DenoiseState::FRAME_SIZE],
        );
        for block in samples.as_chunks_mut::<{ DenoiseState::FRAME_SIZE }>().0 {
            for (to, from) in input.iter_mut().zip(&*block) {
                *to = from * SCALE;
            }
            state.process_frame(&mut output, &input);
            for (to, from) in block.iter_mut().zip(output) {
                *to = from / SCALE;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two seconds of reproducible low rumble like a fan. Pure white noise is a known weak spot.
    fn fan() -> Vec<f32> {
        let (mut seed, mut rumble) = (1_u32, 0.);
        (0..96_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                rumble = rumble * 0.99 + ((seed >> 16) as f32 / 32768. - 1.) * 0.005;
                rumble
            })
            .collect()
    }
    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|v| v * v).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn enabled_filter_suppresses_a_fan_by_20_db() {
        let before = fan();
        let mut after = before.clone();
        let mut filter = NoiseFilter::default();
        for frame in after.chunks_mut(960) {
            filter.apply(frame, true);
        }
        // The model needs a moment to recognize the noise.
        assert!(rms(&after[48_000..]) < rms(&before[48_000..]) / 10.);
    }
    #[test]
    fn disabled_filter_changes_nothing_and_forgets() {
        let before = fan();
        let mut after = before.clone();
        let mut filter = NoiseFilter::default();
        filter.apply(&mut after[..960], true);
        filter.apply(&mut after[960..], false);
        assert_eq!(after[960..], before[960..]);
        assert!(filter.0.is_none());
    }
}
