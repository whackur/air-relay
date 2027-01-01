//! Finds phones on the LAN over UDP. Answers are candidates, not authenticated devices.
use crate::Problem;
use aws_lc_rs::rand::{generate, SystemRandom};
use std::{
    collections::BTreeSet,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const PORT: u16 = 49383;
const LISTEN: Duration = Duration::from_millis(900);
const POLL: Duration = Duration::from_millis(30);
const MAX_PHONES: usize = 64;

pub(crate) fn nonce() -> Result<u64, aws_lc_rs::error::Unspecified> {
    Ok(u64::from_be_bytes(generate(&SystemRandom::new())?.expose()))
}

struct Probe {
    request: String,
    reply: String,
}
impl Probe {
    fn new() -> Result<Self, aws_lc_rs::error::Unspecified> {
        let nonce = nonce()?;
        Ok(Self {
            request: format!("AIRRELAY/1 DISCOVER {nonce:016x}"),
            reply: format!("AIRRELAY/1 READY {nonce:016x}"),
        })
    }
    fn accept(&self, ip: Ipv4Addr, data: &[u8]) -> bool {
        ip.is_private() && data == self.reply.as_bytes()
    }
}

/// Keeps the current choice while it is still listed; otherwise only a sole candidate is chosen.
pub fn pick(current: Option<Ipv4Addr>, candidates: &[Ipv4Addr]) -> Option<usize> {
    candidates
        .iter()
        .position(|ip| Some(*ip) == current)
        .or((candidates.len() == 1).then_some(0))
}

// On Windows the adapter prefix list can start with a host route. Use OnLinkPrefixLength.
fn broadcast(ip: Ipv4Addr, prefix: u8) -> Option<Ipv4Addr> {
    if !ip.is_private() || !(1..=30).contains(&prefix) {
        return None;
    }
    let dst = Ipv4Addr::from_bits(ip.to_bits() | (u32::MAX >> prefix));
    dst.is_private().then_some(dst)
}

pub struct Results {
    pub addresses: Vec<Ipv4Addr>,
    pub unconfirmed: bool,
}
impl Results {
    fn new(mut addresses: Vec<Ipv4Addr>, last: Option<Ipv4Addr>) -> Self {
        let unconfirmed = addresses.is_empty() && last.is_some();
        if unconfirmed {
            addresses.extend(last);
        }
        Self {
            addresses,
            unconfirmed,
        }
    }
}
fn on_link(local: Ipv4Addr, prefix: u8, phone: Ipv4Addr) -> bool {
    let Some(dst) = broadcast(local, prefix) else {
        return false;
    };
    let network = dst.to_bits() & !(u32::MAX >> prefix);
    phone.is_private() && phone != local && phone.to_bits() > network && phone < dst
}
pub fn discover(cancel: &AtomicBool) -> Result<Results, Problem> {
    let last = crate::Memory::current().ok().and_then(|s| s.last());
    search(cancel, PORT, last)
}
fn search(cancel: &AtomicBool, port: u16, last: Option<Ipv4Addr>) -> Result<Results, Problem> {
    let mut fallback = None;
    let cancelled = || cancel.load(Ordering::Relaxed);
    if cancelled() {
        return Ok(Results::new(vec![], None));
    }
    let probe = Probe::new().map_err(|_| Problem::SearchFailed)?;
    let mut sockets = Vec::new();
    for interface in if_addrs::get_if_addrs().map_err(|_| Problem::Network)? {
        let if_addrs::IfAddr::V4(v4) = interface.addr else {
            continue;
        };
        let Some(dst) = broadcast(v4.ip, v4.prefixlen) else {
            continue;
        };
        let target = last.filter(|&ip| on_link(v4.ip, v4.prefixlen, ip));
        fallback = fallback.or(target);
        let Ok(sock) = UdpSocket::bind((v4.ip, 0)) else {
            continue;
        };
        if cancelled() {
            return Ok(Results::new(vec![], None));
        }
        if sock.set_nonblocking(true).is_err() {
            continue;
        }
        let send = |ip| sock.send_to(probe.request.as_bytes(), (ip, port)).is_ok();
        let direct = target.is_some_and(send);
        let sent = sock.set_broadcast(true).is_ok() && send(dst);
        if direct || sent {
            sockets.push(sock);
        }
    }
    if sockets.is_empty() && fallback.is_none() {
        return Err(Problem::NoLan);
    }
    let until = Instant::now() + LISTEN;
    let mut found = BTreeSet::new();
    let mut data = [0; 128];
    'receive: while Instant::now() < until && !cancelled() {
        for socket in &sockets {
            for _ in 0..32 {
                let Ok((n, SocketAddr::V4(from))) = socket.recv_from(&mut data) else {
                    break;
                };
                if probe.accept(*from.ip(), &data[..n]) {
                    found.insert(*from.ip());
                    if found.len() >= MAX_PHONES {
                        break 'receive;
                    }
                }
            }
        }

        std::thread::sleep(POLL);
    }
    Ok(Results::new(found.into_iter().collect(), fallback))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_private_reply() {
        let q = Probe::new().unwrap();
        let other = Probe::new().unwrap();
        let nonce = q.request.strip_prefix("AIRRELAY/1 DISCOVER ").unwrap();
        assert_eq!(nonce.len(), 16);
        assert!(nonce
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        let answer = format!("AIRRELAY/1 READY {nonce}");
        let ip = Ipv4Addr::new(192, 168, 1, 2);
        assert!(q.accept(ip, answer.as_bytes()));
        assert!(!other.accept(ip, answer.as_bytes()));
        assert!(!q.accept(ip, format!("{answer}\n").as_bytes()));
        for bad in [Ipv4Addr::LOCALHOST, Ipv4Addr::new(8, 8, 8, 8)] {
            assert!(!q.accept(bad, answer.as_bytes()));
        }
    }

    #[test]
    fn picks_sole_phone_and_keeps_choice() {
        let a = Ipv4Addr::new(10, 0, 0, 1);
        let b = Ipv4Addr::new(10, 0, 0, 2);
        assert_eq!(pick(None, &[a]), Some(0));
        assert_eq!(pick(None, &[a, b]), None);
        assert_eq!(pick(Some(b), &[a, b]), Some(1));
        assert_eq!(pick(Some(b), &[a]), Some(0));
        assert_eq!(pick(Some(a), &[]), None);
    }
    #[test]
    fn cancelled_scan_never_sends() {
        let found = search(&AtomicBool::new(true), PORT, None).unwrap();
        assert!(found.addresses.is_empty());
    }

    #[test]
    fn broadcast_uses_on_link_prefix_not_host_route() {
        let ip = Ipv4Addr::new(172, 17, 3, 1);
        assert_eq!(broadcast(ip, 23), Some(Ipv4Addr::new(172, 17, 3, 255)));
        assert_eq!(broadcast(ip, 32), None);
        assert_eq!(broadcast(ip, 0), None);
        assert_eq!(broadcast(Ipv4Addr::LOCALHOST, 8), None);
    }
    #[test]
    #[ignore = "sends one LAN broadcast; requires a private adapter"]
    fn lan_probe() {
        let local: Vec<_> = if_addrs::get_if_addrs()
            .unwrap()
            .iter()
            .map(|i| i.ip())
            .filter(|a| matches!(a,std::net::IpAddr::V4(v) if v.is_private()))
            .collect();
        // Windows may reserve 49383 locally; only the phone needs to listen on that port.
        let listener = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        listener
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let peer = std::thread::spawn(move || {
            let mut data = [0; 128];
            let (n, from) = listener.recv_from(&mut data).unwrap();
            assert!(local.contains(&from.ip()));
            let nonce = std::str::from_utf8(&data[..n])
                .unwrap()
                .strip_prefix("AIRRELAY/1 DISCOVER ")
                .unwrap();
            assert_eq!(nonce.len(), 16);
            let reply = format!("AIRRELAY/1 READY {nonce}");
            for _ in 0..2 {
                listener.send_to(reply.as_bytes(), from).unwrap();
            }
            from.ip()
        });
        let hits = search(&AtomicBool::new(false), port, None)
            .unwrap()
            .addresses;
        let source = peer.join().unwrap();
        assert_eq!(hits.iter().filter(|&&ip| ip == source).count(), 1);
    }

    #[test]
    fn fallback_only_on_same_lan() {
        let local = Ipv4Addr::new(192, 168, 1, 129);
        let phone = Ipv4Addr::new(192, 168, 1, 140);
        assert!(on_link(local, 25, phone));
        for n in [0, 12, 128, 129, 255] {
            assert!(!on_link(local, 25, Ipv4Addr::new(192, 168, 1, n)));
        }
        let result = Results::new(vec![], Some(phone));
        assert!(result.unconfirmed);
        assert_eq!(result.addresses, [phone]);
        let live = Results::new(vec![local], Some(phone));
        assert!(!live.unconfirmed);
        assert_eq!(live.addresses, [local]);
    }
}
