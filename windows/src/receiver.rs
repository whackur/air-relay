//! Moves a phone's PCM stream into the virtual audio cable.
use crate::{
    audio::{self, Render, FRAME_BYTES, SAMPLE_RATE},
    connection::{open, parse_address, valid_code, CodeRejected},
    Memory, ResultBox,
};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    ErrorKind,
};
use std::{
    io::Read,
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

/// Plays one phone session until `stop` is set or the connection ends.
pub fn receive(
    ip: &str,
    code: &str,
    stop: Arc<AtomicBool>,
    status: impl Fn(&str),
    mut render: Render,
) -> ResultBox<()> {
    let ip = parse_address(ip).ok_or("같은 Wi-Fi에 있는 휴대폰의 IPv4 주소를 확인하세요.")?;
    if !code.is_empty() && !valid_code(code) {
        return Err("연결 코드는 숫자 6자리입니다.".into());
    }
    let store = Memory::current()?;
    if code.is_empty() && !store.paired() {
        return Err(CodeRejected::first_connection().into());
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
        .ok_or("VB-CABLE의 CABLE Input 장치가 없습니다.")?;
    let config = cpal::StreamConfig {
        channels: 2,
        sample_rate: SAMPLE_RATE,
        buffer_size: cpal::BufferSize::Default,
    };
    let buffer = Arc::new(Mutex::new(audio::queue()));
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
    let mut frame = [0; FRAME_BYTES];
    tls.read_exact(&mut frame)?;
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    audio::push(&mut buffer.lock().unwrap(), &frame);
    status(if store.save(ip).is_err() {
        "연결됨  ·  최근 주소 저장 실패"
    } else {
        "연결됨  ·  48 kHz  /  PCM 16비트  ·  Air Relay"
    });
    while !stop.load(Ordering::Relaxed) {
        if failed.load(Ordering::Relaxed) {
            return Err("오디오 장치 연결이 끊겼습니다.".into());
        }
        tls.read_exact(&mut frame)?;
        audio::push(&mut buffer.lock().unwrap(), &frame);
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
