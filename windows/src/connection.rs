//! TLS session with a phone and the check that it is the one the user meant.
use crate::{Memory, Problem, ResultBox};
use rustls::pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer};
use std::{
    io::Read,
    net::{Ipv4Addr, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

pub const CODE_DIGITS: usize = 6;
const PHONE_PORT: u16 = 49382;
const TIMEOUT: Duration = Duration::from_secs(3);
const PC_CERT: &str = "pc-cert.pem";
const PC_KEY: &str = "pc.key";
const ALPN: &[u8] = b"airrelay/2";
const MAGIC_V1: &[u8] = b"WM01";
const MAGIC_V2: &[u8] = b"WM02";
const HEADER_BYTES: usize = MAGIC_V1.len() + CODE_DIGITS;

/// Accepts only LAN addresses. A pasted `ip:port` works because the port is fixed and never asked for.
pub fn parse_address(text: &str) -> Option<Ipv4Addr> {
    let host = text.trim().split(':').next()?;
    host.parse()
        .ok()
        .filter(|ip: &Ipv4Addr| ip.is_private() || (cfg!(test) && ip.is_loopback()))
}

pub fn valid_code(code: &str) -> bool {
    code.len() == CODE_DIGITS && code.bytes().all(|b| b.is_ascii_digit())
}

fn verify(stream: &mut impl Read, v2: bool, code: &str, store: &Memory) -> ResultBox<()> {
    if !v2 && code.is_empty() {
        return Err(Problem::LegacyCode.into());
    }
    let mut header = [0; HEADER_BYTES];
    stream.read_exact(&mut header)?;
    let (magic, sent) = header.split_at(MAGIC_V1.len());
    let matches = code.as_bytes() == sent;
    if !v2 {
        if magic != MAGIC_V1 || !matches || !valid_code(code) {
            return Err(Problem::WrongCode.into());
        }
        return Ok(());
    }
    if magic != MAGIC_V2 || !sent.iter().all(u8::is_ascii_digit) || (!code.is_empty() && !matches) {
        return Err(Problem::WrongFormat.into());
    }
    let mut id = [0; 32];
    stream.read_exact(&mut id)?;
    if !code.is_empty() {
        store.enroll(&id).map_err(|_| Problem::SavePhone)?;
    } else if !store.recognizes(&id) {
        return Err(Problem::UnknownPhone.into());
    }
    Ok(())
}

pub(crate) type Tls = rustls::StreamOwned<rustls::ServerConnection, TcpStream>;
pub(crate) fn open(ip: Ipv4Addr, code: &str, store: &Memory, stop: &AtomicBool) -> ResultBox<Tls> {
    let home = Memory::current()?;
    // Windows build uses ring until aws-lc-rs 1.18 is available.
    #[allow(deprecated)]
    let mut cfg = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()?
    .with_no_client_auth()
    .with_single_cert(
        vec![CertificateDer::from_pem_file(home.path(PC_CERT))?],
        PrivateKeyDer::from_pem_file(home.path(PC_KEY))?,
    )?;
    cfg.alpn_protocols = vec![ALPN.to_vec()];
    let tcp = TcpStream::connect_timeout(&(ip, PHONE_PORT).into(), TIMEOUT)
        .map_err(|_| Problem::NoAnswer)?;
    tcp.set_read_timeout(Some(TIMEOUT))?;
    tcp.set_write_timeout(Some(TIMEOUT))?;
    let mut tls = rustls::StreamOwned::new(rustls::ServerConnection::new(Arc::new(cfg))?, tcp);

    while tls.conn.is_handshaking() {
        tls.conn.complete_io(&mut tls.sock)?;
    }
    let v2 = tls.conn.alpn_protocol() == Some(ALPN);
    if stop.load(Ordering::Relaxed) {
        return Err(Problem::Cancelled.into());
    }
    verify(&mut tls, v2, code, store)?;
    Ok(tls)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{audio::FRAME_BYTES, memory::tests::Temp};
    #[test]
    fn legacy_phone_needs_its_exact_code() {
        let tmp = Temp::new();
        let check = |bytes: &[u8], code| verify(&mut &bytes[..], false, code, &tmp.store());
        assert!(check(b"WM01123456", "123456").is_ok());
        for bad in [&b"WM01123457"[..], b"WM02123456", b"WM01"] {
            assert!(check(bad, "123456").is_err());
        }
        let error = check(b"WM01123456", "").unwrap_err();
        assert_eq!(Problem::of(&*error), Some(Problem::LegacyCode));
    }
    #[test]
    fn only_explicit_correct_code_enrolls() {
        let tmp = Temp::new();
        let store = tmp.store();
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
        store.forget().unwrap();
        assert!(!check(b"WM02999999", 7, ""));
    }

    #[test]
    #[ignore = "requires two local JVM TLS sessions; no audio output"]
    fn paired_probe() {
        let tmp = Temp::new();
        let store = tmp.store();
        let pin = std::env::var("AIR_TEST_CODE").unwrap();
        assert_eq!(pin.len(), 6);
        for code in [pin.as_str(), ""] {
            let mut tls = open(Ipv4Addr::LOCALHOST, code, &store, &AtomicBool::new(false)).unwrap();
            assert_eq!(tls.conn.alpn_protocol(), Some(ALPN));
            let mut frame = [0; FRAME_BYTES];
            tls.read_exact(&mut frame).unwrap();
            assert!(frame.iter().all(|b| *b == 0));
            assert!(store.paired());
            tls.conn.send_close_notify();
            let _ = tls.conn.write_tls(&mut tls.sock);
        }
    }
}
