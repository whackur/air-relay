//! Moves a phone's PCM stream into the virtual audio cable.
use crate::{
    audio::{self, Render, FRAME_BYTES, SAMPLE_RATE},
    connection::{open, parse_address, valid_code},
    noise::NoiseFilter,
    Memory, Problem, ResultBox,
};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    ErrorKind,
};
use std::{
    io::{self, Read},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

const CABLE_INPUT: &str = "CABLE Input";

/// The stream keeps playing after these reports.
fn fatal(kind: ErrorKind) -> bool {
    !matches!(
        kind,
        ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged
    )
}

/// A phone that stops on purpose closes TLS properly, which reads as an orderly end.
fn read_frame(stream: &mut impl Read, frame: &mut [u8; FRAME_BYTES]) -> Result<(), Problem> {
    let mut used = 0;
    while used < frame.len() {
        match stream.read(&mut frame[used..]) {
            Ok(0) => return Err(Problem::PhoneStopped),
            Ok(n) => used += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Problem::ConnectionLost),
        }
    }
    Ok(())
}

/// Plays one phone session until `stop` is set or the connection ends. `connected` learns whether
/// the address was remembered.
pub fn receive(
    ip: &str,
    code: &str,
    stop: Arc<AtomicBool>,
    connected: impl Fn(bool),
    mut render: Render,
) -> ResultBox<()> {
    let ip = parse_address(ip).ok_or(Problem::BadAddress)?;
    if !code.is_empty() && !valid_code(code) {
        return Err(Problem::BadCode.into());
    }
    let store = Memory::current()?;
    if code.is_empty() && !store.paired() {
        return Err(Problem::FirstCode.into());
    }
    let mut tls = open(ip, code, &store, &stop)?;
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let device = cpal::default_host()
        .output_devices()?
        .find(|d| {
            d.description()
                .is_ok_and(|v| v.name().starts_with(CABLE_INPUT))
        })
        .ok_or(Problem::NoCable)?;
    let config = cpal::StreamConfig {
        channels: 2,
        sample_rate: SAMPLE_RATE,
        buffer_size: cpal::BufferSize::Default,
    };
    let buffer = Arc::new(Mutex::new(audio::queue()));
    let controls = render.controls();
    let q = buffer.clone();
    let failed = Arc::new(AtomicBool::new(false));
    let flag = failed.clone();

    let stream = device.build_output_stream(
        config,
        move |data: &mut [f32], _| {
            let mut queue = q.try_lock().ok();
            render.fill(data, queue.as_deref_mut());
        },
        move |e| {
            if fatal(e.kind()) {
                flag.store(true, Ordering::Relaxed);
            }
        },
        None,
    )?;
    stream.play()?;
    let mut filter = NoiseFilter::default();
    let mut enqueue = |frame: &[u8; FRAME_BYTES]| {
        let mut samples = audio::decode(frame);
        filter.apply(&mut samples, controls.denoising());
        audio::push(&mut buffer.lock().unwrap(), &samples);
    };
    let mut frame = [0; FRAME_BYTES];
    read_frame(&mut tls, &mut frame)?;
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    enqueue(&frame);
    connected(store.save(ip).is_ok());
    while !stop.load(Ordering::Relaxed) {
        if failed.load(Ordering::Relaxed) {
            return Err(Problem::DeviceLost.into());
        }
        read_frame(&mut tls, &mut frame)?;
        enqueue(&frame);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn glitches_do_not_end_the_session() {
        assert!(!fatal(ErrorKind::Xrun));
        assert!(fatal(ErrorKind::DeviceNotAvailable) && fatal(ErrorKind::StreamInvalidated));
    }
    #[test]
    fn orderly_end_differs_from_a_broken_connection() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::UnexpectedEof.into())
            }
        }
        let mut frame = [0; FRAME_BYTES];
        let half = [1; FRAME_BYTES / 2];
        assert_eq!(read_frame(&mut half.chain(&half[..]), &mut frame), Ok(()));
        assert_eq!(
            read_frame(&mut &half[..], &mut frame),
            Err(Problem::PhoneStopped)
        );
        assert_eq!(
            read_frame(&mut half.chain(Broken), &mut frame),
            Err(Problem::ConnectionLost)
        );
    }
    #[test]
    #[ignore = "requires local TLS sender and VB-CABLE"]
    fn cable_probe() {
        let stop = Arc::new(AtomicBool::new(false));
        let signal = stop.clone();
        receive(
            "127.0.0.1",
            &std::env::var("AIR_TEST_CODE").unwrap(),
            stop,
            move |_| {
                let s = signal.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(2));
                    s.store(true, Ordering::Relaxed);
                });
            },
            audio::monitor(Arc::default()).0,
        )
        .unwrap();
    }
}
