pub mod discovery;
use std::io::{self, Read};
fn authenticate(stream: &mut impl Read, code: &str) -> io::Result<()> {
    let mut hello = [0; 10];
    stream.read_exact(&mut hello)?;
    if &hello[..4] != b"WM01"
        || &hello[4..] != code.as_bytes()
        || !code.bytes().all(|c| c.is_ascii_digit())
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "연결 코드가 다릅니다.",
        ));
    }
    Ok(())
}
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustls::pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer};
use std::{
    collections::VecDeque,
    net::{Ipv4Addr, TcpStream},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

fn push(q: &mut VecDeque<f32>, bytes: &[u8]) {
    q.extend(
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|v| i16::from_le_bytes([v[0], v[1]]) as f32 / 32768.0),
    );
    if q.len() > 5760 {
        q.drain(..q.len() - 2880);
    }
}
type ResultBox<T> = Result<T, Box<dyn std::error::Error>>;

use std::sync::atomic::AtomicUsize;

pub struct Controls {
    percent: AtomicUsize,
    muted: AtomicBool,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            percent: 100.into(),
            muted: false.into(),
        }
    }
}
impl Controls {
    pub fn volume(&self, percent: usize) {
        self.percent.store(percent.min(200), Ordering::Relaxed);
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
    let (writer, reader) = rtrb::RingBuffer::new(512);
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
    fn fill(&mut self, data: &mut [f32], mut samples: Option<&mut VecDeque<f32>>) {
        let gain = if self.controls.muted.load(Ordering::Relaxed) {
            0.
        } else {
            self.controls.percent.load(Ordering::Relaxed) as f32 / 100.
        };
        self.ready |= samples.as_ref().is_some_and(|q| q.len() >= 1920);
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
            // One signed envelope column per 5 ms of actual stereo output, including silence.
            self.level.clipped |= amplified >= 32767. / 32768. || amplified <= -1.;
            if self.count == 0 {
                self.level.min = x;
                self.level.max = x;
            } else {
                self.level.min = self.level.min.min(x);
                self.level.max = self.level.max.max(x);
            }
            self.count += 1;
            if self.count == 240 {
                let _ = self.writer.push(std::mem::take(&mut self.level));
                self.count = 0;
            }
        }
    }
}
pub fn receive(
    ip: &str,
    code: &str,
    stop: Arc<AtomicBool>,
    status: impl Fn(&str),
) -> ResultBox<()> {
    let (render, _meter) = monitor(Arc::default());
    receive_with_monitor(ip, code, stop, status, render)
}
pub fn receive_with_monitor(
    ip: &str,
    code: &str,
    stop: Arc<AtomicBool>,
    status: impl Fn(&str),
    mut render: Render,
) -> ResultBox<()> {
    let ip = ip
        .trim()
        .parse::<Ipv4Addr>()
        .map_err(|_| "휴대폰 IPv4 주소를 확인하세요.")?;
    if !(ip.is_private() || (cfg!(test) && ip.is_loopback()))
        || (!code.is_empty() && code.len() != 6)
        || !code.bytes().all(|b| b.is_ascii_digit())
    {
        return Err("사설 IP와 숫자 여섯 자리를 입력하세요.".into());
    }
    let store = Memory::current()?;
    if code.is_empty() && !store.paired() {
        return Err("처음 연결할 때는 연결 코드 6자리가 필요합니다.".into());
    }
    let mut tls = open(ip, code, &store, &stop)?;
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let device = cpal::default_host()
        .output_devices()?
        .find(|d| d.name().unwrap_or_default().starts_with("CABLE Input"))
        .ok_or("VB-CABLE의 CABLE Input 장치가 없습니다.")?;
    let config = cpal::StreamConfig {
        channels: 2,
        sample_rate: cpal::SampleRate(48000),
        buffer_size: cpal::BufferSize::Default,
    };
    let buffer = Arc::new(Mutex::new(VecDeque::<f32>::with_capacity(7680)));
    let q = buffer.clone();
    let failed = Arc::new(AtomicBool::new(false));
    let flag = failed.clone();

    let audio = device.build_output_stream(
        &config,
        move |data: &mut [f32], _| {
            let mut queue = q.try_lock().ok();
            render.fill(data, queue.as_deref_mut());
        },
        move |_| flag.store(true, Ordering::Relaxed),
        None,
    )?;
    audio.play()?;
    let mut frame = [0; 1920];
    tls.read_exact(&mut frame)?;
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    push(&mut buffer.lock().unwrap(), &frame);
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
        push(&mut buffer.lock().unwrap(), &frame);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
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
        )
        .unwrap();
    }
    #[test]
    fn bounded_audio() {
        let mut q = VecDeque::new();
        for _ in 0..20 {
            push(&mut q, &[0; 1920]);
        }
        assert!(q.len() <= 5760);
        push(&mut q, &[0, 64, 0, 192]);
        assert_eq!(q.pop_back(), Some(-0.5));
        assert_eq!(q.pop_back(), Some(0.5));
    }
    #[test]
    fn only_paired_audio() {
        assert!(authenticate(&mut &b"WM01123456"[..], "123456").is_ok());
        for bad in [&b"WM01123457"[..], b"WM02123456", b"WM01"] {
            assert!(authenticate(&mut &bad[..], "123456").is_err());
        }
    }
}
#[cfg(test)]
mod monitor_tests {
    use super::*;
    #[test]
    fn output_tracks_gain_clip_and_mute() {
        let controls = Arc::new(Controls::default());
        let (mut render, mut meter) = monitor(controls.clone());
        let mut q = VecDeque::new();
        for _ in 0..1200 {
            push(&mut q, &[0, 64, 0, 160]);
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
use std::fs;
pub struct Memory(PathBuf);
impl Memory {
    pub fn last(&self) -> Option<Ipv4Addr> {
        fs::read_to_string(self.0.join("last-ip"))
            .ok()?
            .parse()
            .ok()
            .filter(Ipv4Addr::is_private)
    }
    fn save(&self, ip: Ipv4Addr) -> io::Result<()> {
        if ip.is_private() {
            fs::write(self.0.join("last-ip"), ip.to_string())?;
        }
        Ok(())
    }

    pub fn current() -> io::Result<Self> {
        Ok(Self(
            PathBuf::from(
                std::env::var_os("USERPROFILE")
                    .ok_or_else(|| io::Error::other("사용자 폴더 없음"))?,
            )
            .join(".air-relay"),
        ))
    }
    fn digest(&self) -> Option<[u8; 32]> {
        fs::read(self.0.join("phone.sha256")).ok()?.try_into().ok()
    }
    pub fn paired(&self) -> bool {
        self.digest().is_some()
    }
    pub fn forget(&self) -> io::Result<()> {
        for file in ["phone.sha256", "last-ip"] {
            match fs::remove_file(self.0.join(file)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }
}
const ALPN: &[u8] = b"airrelay/2";
fn verify(stream: &mut impl Read, v2: bool, code: &str, store: &Memory) -> io::Result<()> {
    if !v2 {
        if code.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "구버전 휴대폰은 연결 코드가 필요합니다.",
            ));
        }
        return authenticate(stream, code);
    }
    let mut header = [0; 10];
    stream.read_exact(&mut header)?;
    if &header[..4] != b"WM02"
        || !header[4..].iter().all(u8::is_ascii_digit)
        || (!code.is_empty() && code.as_bytes() != &header[4..])
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "연결 코드 또는 통신 형식이 다릅니다.",
        ));
    }
    let mut id = [0; 32];
    stream.read_exact(&mut id)?;
    let digest = ring::digest::digest(&ring::digest::SHA256, &id);
    if code.is_empty() {
        if store.digest().as_ref().map(|d| d.as_slice()) != Some(digest.as_ref()) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "기억한 휴대폰이 아닙니다. 연결 코드를 입력하세요.",
            ));
        }
    } else {
        fs::write(store.0.join("phone.sha256"), digest.as_ref())
            .map_err(|_| io::Error::other("휴대폰 기억 저장 실패"))?;
    }
    Ok(())
}
type Tls = rustls::StreamOwned<rustls::ServerConnection, TcpStream>;
fn open(ip: Ipv4Addr, code: &str, store: &Memory, stop: &AtomicBool) -> ResultBox<Tls> {
    let home = Memory::current()?.0;
    // Windows build uses ring until aws-lc-rs 1.18 is available.
    #[allow(deprecated)]
    let mut cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()?
    .with_no_client_auth()
    .with_single_cert(
        vec![CertificateDer::from_pem_file(home.join("pc-cert.pem"))?],
        PrivateKeyDer::from_pem_file(home.join("pc.key"))?,
    )?;
    cfg.alpn_protocols = vec![ALPN.to_vec()];
    let timeout = Duration::from_secs(3);
    let tcp = TcpStream::connect_timeout(&(ip, 49382).into(), timeout)
        .map_err(|_| "휴대폰이 응답하지 않습니다. 휴대폰에서 시작을 눌렀는지 확인하세요.")?;
    tcp.set_read_timeout(Some(timeout))?;
    tcp.set_write_timeout(Some(timeout))?;
    let mut tls = rustls::StreamOwned::new(rustls::ServerConnection::new(Arc::new(cfg))?, tcp);

    while tls.conn.is_handshaking() {
        tls.conn.complete_io(&mut tls.sock)?;
    }
    let v2 = tls.conn.alpn_protocol() == Some(ALPN);
    if stop.load(Ordering::Relaxed) {
        return Err("연결 취소".into());
    }
    verify(&mut tls, v2, code, store)?;
    Ok(tls)
}

#[cfg(test)]
mod pairing_tests {
    use super::*;
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let mut bytes = [0; 12];
            getrandom::getrandom(&mut bytes).unwrap();
            let path = std::env::temp_dir().join(format!("air-relay-{bytes:x?}"));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn only_explicit_correct_code_enrolls() {
        let tmp = Temp::new();
        let store = Memory(tmp.0.clone());
        let check = |header: &[u8], id: u8, code: &str| {
            let bytes = [header, &[id; 32]].concat();
            verify(&mut bytes.as_slice(), true, code, &store).is_ok()
        };
        assert!(!check(b"WM02123456", 7, ""));
        assert!(!check(b"WM02123456", 7, "234567"));
        assert!(check(b"WM02123456", 7, "123456"));
        assert!(check(b"WM02999999", 7, ""));
        assert!(!check(b"WM02999999", 7, "123456"));
        assert!(!check(b"WM02999999", 8, ""));
        assert!(!check(b"WM02abcdef", 7, ""));
        assert!(!check(b"WM01123456", 7, "123456"));
        assert!(verify(&mut &b"WM01123456"[..], false, "", &store).is_err());
        assert!(verify(&mut &b"WM02123456"[..], false, "123456", &store).is_err());
        assert_eq!(
            std::fs::read(tmp.0.join("phone.sha256")).unwrap(),
            ring::digest::digest(&ring::digest::SHA256, &[7; 32]).as_ref()
        );
        store.forget().unwrap();
        assert!(!check(b"WM02999999", 7, ""));
    }

    #[test]
    fn private_address_only() {
        let tmp = Temp::new();
        let s = Memory(tmp.0.clone());
        let ip = Ipv4Addr::new(192, 168, 0, 42);
        s.save(ip).unwrap();
        s.save(Ipv4Addr::LOCALHOST).unwrap();
        assert_eq!(s.last(), Some(ip));
        s.forget().unwrap();
        assert_eq!(s.last(), None);
    }
    #[test]
    #[ignore = "requires two local JVM TLS sessions; no audio output"]
    fn paired_probe() {
        let tmp = Temp::new();
        let store = Memory(tmp.0.clone());
        let pin = std::env::var("AIR_TEST_CODE").unwrap();
        assert_eq!(pin.len(), 6);
        for code in [pin.as_str(), ""] {
            let mut tls = open(Ipv4Addr::LOCALHOST, code, &store, &AtomicBool::new(false)).unwrap();
            assert_eq!(tls.conn.alpn_protocol(), Some(ALPN));
            let mut frame = [0; 1920];
            tls.read_exact(&mut frame).unwrap();
            assert!(frame.iter().all(|b| *b == 0));
            assert!(store.paired());
            tls.conn.send_close_notify();
            let _ = tls.conn.write_tls(&mut tls.sock);
        }
    }
}
