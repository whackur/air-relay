//! Decides whether a lost connection is tried again.
use super::notice::Notice;
use air_relay::{discovery, Problem};
use std::{
    net::Ipv4Addr,
    time::{Duration, Instant},
};

/// The phone waits equally long with its microphone off.
const LIMIT: Duration = Duration::from_secs(120);
const INTERVAL: Duration = Duration::from_secs(1);
/// Interruptions shorter than this are not worth a notification.
const QUIET: Duration = Duration::from_secs(15);
/// An unstable network must not produce a stream of notifications.
const COOLDOWN: Duration = Duration::from_secs(600);

#[derive(Debug, PartialEq)]
pub enum Next {
    Retry,
    End(Notice),
}

/// One connection the user asked for, including its automatic continuations.
pub struct Call {
    pub addr: Ipv4Addr,
    pub code: String,
    /// Sound arrived at least once, so a failure is an interruption and not a wrong setup.
    was_live: bool,
    give_up: Option<Instant>,
    next: Instant,
    announced: bool,
    last_announced: Option<Instant>,
}
impl Call {
    pub fn new(addr: Ipv4Addr, code: String, now: Instant) -> Self {
        Self {
            addr,
            code,
            was_live: false,
            give_up: None,
            next: now,
            announced: false,
            last_announced: None,
        }
    }
    pub fn was_live(&self) -> bool {
        self.was_live
    }
    pub fn due(&self, now: Instant) -> bool {
        now >= self.next
    }
    /// Moves to the phone's new address if it no longer answers at the old one.
    pub fn follow(&mut self, found: &discovery::Results) {
        if found.unconfirmed {
            return;
        }
        if let Some(i) = discovery::pick(Some(self.addr), &found.addresses) {
            self.addr = found.addresses[i];
        }
    }
    /// Returns whether to announce the recovery, which only follows an announced loss.
    pub fn live(&mut self) -> bool {
        self.was_live = true;
        self.give_up = None;
        std::mem::take(&mut self.announced)
    }
    /// Returns once per long interruption whether to announce it.
    pub fn loss_is_news(&mut self, now: Instant) -> bool {
        let Some(give_up) = self.give_up else {
            return false;
        };
        let long = now + LIMIT >= give_up + QUIET;
        let rested = self.last_announced.is_none_or(|t| now >= t + COOLDOWN);
        if self.announced || !long || !rested {
            return false;
        }
        self.announced = true;
        self.last_announced = Some(now);
        true
    }
    pub fn ended(&mut self, why: Notice, now: Instant, registered: bool) -> Next {
        let first = self.give_up.is_none();
        match &why {
            _ if !self.was_live => return Next::End(why),
            Notice::Error(_)
            | Notice::Failed(
                Problem::ConnectionLost
                | Problem::PhoneSilent
                | Problem::DeviceLost
                | Problem::NoAnswer,
            ) => {}
            // A restarted phone shows a new code, but it was registered with the old one.
            Notice::Failed(problem)
                if problem.code_rejected() && !first && registered && !self.code.is_empty() =>
            {
                self.code.clear();
            }
            _ => return Next::End(why),
        }
        if now >= *self.give_up.get_or_insert(now + LIMIT) {
            return Next::End(Notice::ReconnectFailed);
        }
        self.next = now + INTERVAL;
        Next::Retry
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const LOST: Notice = Notice::Failed(Problem::ConnectionLost);
    const SILENT: Notice = Notice::Failed(Problem::NoAnswer);

    fn call(code: &str) -> (Call, Instant) {
        let now = Instant::now();
        (Call::new(Ipv4Addr::LOCALHOST, code.into(), now), now)
    }
    #[test]
    fn a_connection_that_never_worked_is_not_repeated() {
        let (mut call, now) = call("");
        assert_eq!(call.ended(SILENT, now, true), Next::End(SILENT));
    }
    #[test]
    fn an_interruption_is_retried_until_the_limit() {
        let (mut call, now) = call("");
        assert!(!call.live());
        assert_eq!(call.ended(LOST, now, true), Next::Retry);
        assert!(!call.due(now) && call.due(now + INTERVAL));
        let later = now + LIMIT / 2;
        assert_eq!(call.ended(SILENT, later, true), Next::Retry);
        let end = now + LIMIT;
        assert_eq!(
            call.ended(SILENT, end, true),
            Next::End(Notice::ReconnectFailed)
        );
    }
    #[test]
    fn success_renews_the_limit() {
        let (mut call, now) = call("");
        call.live();
        call.ended(LOST, now, true);
        call.live();
        let later = now + LIMIT * 2;
        assert_eq!(call.ended(LOST, later, true), Next::Retry);
    }
    #[test]
    fn a_new_address_is_followed_only_when_it_is_clear() {
        let (mut call, _) = call("");
        let [a, b, c] = [1, 2, 3].map(|n| Ipv4Addr::new(10, 0, 0, n));
        call.addr = a;
        let mut check = |addresses: &[Ipv4Addr], unconfirmed, expected| {
            call.follow(&discovery::Results {
                addresses: addresses.to_vec(),
                unconfirmed,
            });
            assert_eq!(call.addr, expected);
        };
        check(&[b], true, a);
        check(&[], false, a);
        check(&[b, c], false, a);
        check(&[a, b], false, a);
        check(&[b], false, b);
    }
    #[test]
    fn short_or_repeated_interruptions_stay_quiet() {
        let (mut call, mut now) = call("");
        call.live();
        for _ in 0..20 {
            call.ended(LOST, now, true);
            assert!(!call.loss_is_news(now + QUIET / 2) && !call.live());
            now += QUIET;
        }
        let mut long = |now: Instant| {
            call.ended(LOST, now, true);
            let news = call.loss_is_news(now + QUIET);
            assert!(!call.loss_is_news(now + QUIET * 2));
            (news, call.live())
        };
        assert_eq!(long(now), (true, true));
        assert_eq!(long(now + COOLDOWN / 2), (false, false));
        assert_eq!(long(now + COOLDOWN * 2), (true, true));
    }
    #[test]
    fn stopping_on_the_phone_ends_it() {
        let (mut call, now) = call("");
        call.live();
        let stopped = Notice::Failed(Problem::PhoneStopped);
        assert_eq!(call.ended(stopped.clone(), now, true), Next::End(stopped));
    }
    #[test]
    fn an_outdated_code_is_dropped_once_for_a_registered_phone() {
        let (mut call, now) = call("123456");
        call.live();
        call.ended(LOST, now, true);
        let wrong = Notice::Failed(Problem::WrongFormat);
        assert_eq!(call.ended(wrong.clone(), now, true), Next::Retry);
        assert!(call.code.is_empty());
        assert_eq!(call.ended(wrong.clone(), now, true), Next::End(wrong));
    }
}
