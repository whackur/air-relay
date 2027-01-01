//! The registered phone and the last address that worked, kept in the user profile.
use std::{fs, io, net::Ipv4Addr, path::PathBuf};

const LAST_ADDRESS: &str = "last-ip";
const PHONE_DIGEST: &str = "phone.sha256";

pub struct Memory(PathBuf);
impl Memory {
    pub(crate) fn last(&self) -> Option<Ipv4Addr> {
        fs::read_to_string(self.0.join(LAST_ADDRESS))
            .ok()?
            .parse()
            .ok()
            .filter(Ipv4Addr::is_private)
    }
    pub(crate) fn save(&self, ip: Ipv4Addr) -> io::Result<()> {
        if ip.is_private() {
            fs::write(self.0.join(LAST_ADDRESS), ip.to_string())?;
        }
        Ok(())
    }
    pub fn path(&self, file: &str) -> PathBuf {
        self.0.join(file)
    }
    pub(crate) fn recognizes(&self, id: &[u8]) -> bool {
        self.digest().is_some_and(|saved| saved == digest(id))
    }
    pub(crate) fn enroll(&self, id: &[u8]) -> io::Result<()> {
        fs::write(self.0.join(PHONE_DIGEST), digest(id))
    }
    pub fn current() -> io::Result<Self> {
        Ok(Self(
            PathBuf::from(
                std::env::var_os("USERPROFILE")
                    .ok_or_else(|| io::Error::other(crate::Problem::NoHome))?,
            )
            .join(".air-relay"),
        ))
    }
    fn digest(&self) -> Option<[u8; 32]> {
        fs::read(self.0.join(PHONE_DIGEST)).ok()?.try_into().ok()
    }
    pub fn paired(&self) -> bool {
        self.digest().is_some()
    }
    pub fn forget(&self) -> io::Result<()> {
        for file in [PHONE_DIGEST, LAST_ADDRESS] {
            match fs::remove_file(self.0.join(file)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }
}
fn digest(id: &[u8]) -> [u8; 32] {
    aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, id)
        .as_ref()
        .try_into()
        .expect("SHA-256 is 32 bytes")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) struct Temp(PathBuf);
    impl Temp {
        pub(crate) fn new() -> Self {
            let name = format!("air-relay-{:016x}", crate::discovery::nonce().unwrap());
            let path = std::env::temp_dir().join(name);
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        pub(crate) fn store(&self) -> Memory {
            Memory(self.0.clone())
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn private_address_only() {
        let tmp = Temp::new();
        let s = tmp.store();
        let ip = Ipv4Addr::new(192, 168, 0, 42);
        s.save(ip).unwrap();
        s.save(Ipv4Addr::LOCALHOST).unwrap();
        assert_eq!(s.last(), Some(ip));
        s.forget().unwrap();
        assert_eq!(s.last(), None);
    }
    #[test]
    fn stores_only_the_digest_of_a_phone() {
        let tmp = Temp::new();
        let store = tmp.store();
        store.enroll(&[7; 32]).unwrap();
        assert!(store.recognizes(&[7; 32]) && !store.recognizes(&[8; 32]));
        assert_eq!(
            fs::read(store.path(PHONE_DIGEST)).unwrap(),
            aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &[7; 32]).as_ref()
        );
    }
}
