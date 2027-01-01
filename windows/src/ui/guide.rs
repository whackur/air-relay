//! Decides what the window tells the user to do next.
use super::text::{fill, Text};
use air_relay::Problem;
use std::net::Ipv4Addr;

#[derive(Clone, Copy, PartialEq)]
pub enum Found {
    Searching,
    Live,
    /// Nothing answered; the list only holds the last address that worked.
    Recent,
    Failed(Problem),
}
#[derive(Clone, Copy, PartialEq)]
pub enum Link {
    Idle,
    Connecting,
    Connected,
    Reconnecting,
}

/// Headline and the single next thing to do.
pub fn guide(
    t: &Text,
    link: Link,
    manual: bool,
    found: Found,
    count: usize,
    target: Option<Ipv4Addr>,
    needs_code: bool,
) -> (String, &'static str) {
    match link {
        Link::Connecting => return (t.connecting.into(), t.wait),
        Link::Connected => {
            let ip = target.map(|v| v.to_string()).unwrap_or_default();
            return (fill(t.connected, ip), t.connected_detail);
        }
        Link::Reconnecting => return (t.reconnecting.into(), t.reconnect_detail),
        Link::Idle => {}
    }
    if manual {
        let detail = match target {
            None => t.manual_address,
            Some(_) if needs_code => t.enter_code,
            Some(_) => t.manual_ready,
        };
        return (t.manual_title.into(), detail);
    }
    match found {
        Found::Searching => (t.searching.into(), t.open_phone),
        Found::Failed(why) => (t.problem(why).into(), t.check_network),
        Found::Recent => (t.recent.into(), t.open_phone),
        Found::Live if count == 0 => (t.not_found.into(), t.open_phone),
        Found::Live if target.is_none() => (fill(t.several, count), t.pick_one),
        Found::Live if needs_code => (t.found.into(), t.enter_code),
        Found::Live => (t.found.into(), t.nothing_to_enter),
    }
}

#[cfg(test)]
mod tests {
    use super::{super::text::Language, *};
    #[test]
    fn guide_asks_only_for_what_is_missing() {
        let t = Language::Korean.text();
        let ip = Some(Ipv4Addr::new(192, 168, 0, 10));
        let auto = |found, count, target, needs_code| {
            guide(t, Link::Idle, false, found, count, target, needs_code).1
        };
        assert_eq!(auto(Found::Live, 1, ip, false), t.nothing_to_enter);
        assert_eq!(auto(Found::Live, 1, ip, true), t.enter_code);
        assert_eq!(auto(Found::Live, 2, None, false), t.pick_one);
        assert_eq!(auto(Found::Live, 0, None, false), t.open_phone);
        assert_eq!(auto(Found::Recent, 0, ip, false), t.open_phone);
        let typed = |target| guide(t, Link::Idle, true, Found::Live, 1, target, true).1;
        assert_eq!(typed(None), t.manual_address);
        assert_eq!(typed(ip), t.enter_code);
    }
}
