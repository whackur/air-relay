//! Decides what the window tells the user to do next.
use std::net::Ipv4Addr;

#[derive(Clone, Copy, PartialEq)]
pub enum Found {
    Searching,
    Live,
    /// Nothing answered; the list only holds the last address that worked.
    Recent,
    Failed(&'static str),
}
#[derive(Clone, Copy, PartialEq)]
pub enum Link {
    Idle,
    Connecting,
    Connected,
}

/// Headline and the single next thing to do.
pub fn guide(
    link: Link,
    manual: bool,
    found: Found,
    count: usize,
    target: Option<Ipv4Addr>,
    needs_code: bool,
) -> (String, &'static str) {
    let ip = target.map(|v| v.to_string()).unwrap_or_default();
    match link {
        Link::Connecting => return ("연결하는 중…".into(), "잠시만 기다려 주세요."),
        Link::Connected => {
            return (
                format!("연결됨  ·  {ip}"),
                "브라우저나 통화 앱에서 마이크로 Air Relay를 선택하세요.",
            )
        }
        Link::Idle => {}
    }
    let act = if needs_code {
        "휴대폰 화면에 보이는 6자리 연결 코드를 입력하세요."
    } else {
        "입력할 것이 없습니다. 바로 마이크 연결을 누르세요."
    };
    const OPEN_PHONE: &str = "휴대폰에서 Air Relay를 열고 시작을 누르면 자동으로 찾습니다.";
    if manual {
        return (
            "주소 직접 입력  ·  포트 번호 불필요".into(),
            if target.is_none() {
                "휴대폰 화면에 보이는 주소만 입력하세요."
            } else if needs_code {
                act
            } else {
                "마이크 연결을 누르세요."
            },
        );
    }
    match found {
        Found::Searching => ("휴대폰을 찾는 중…".into(), OPEN_PHONE),
        Found::Failed(why) => (
            why.into(),
            "PC의 Wi-Fi 연결을 확인하거나 직접 입력을 누르세요.",
        ),
        Found::Recent => ("휴대폰이 아직 응답하지 않습니다".into(), OPEN_PHONE),
        Found::Live if count == 0 => ("휴대폰을 찾지 못했습니다".into(), OPEN_PHONE),
        Found::Live if target.is_none() => (
            format!("휴대폰 {count}대를 찾았습니다"),
            "목록에서 휴대폰 화면의 주소와 같은 것을 고르세요.",
        ),
        Found::Live => ("휴대폰을 찾았습니다".into(), act),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guide_asks_only_for_what_is_missing() {
        let ip = Some(Ipv4Addr::new(192, 168, 0, 10));
        let auto = |found, count, target, needs_code| {
            guide(Link::Idle, false, found, count, target, needs_code)
        };
        assert!(auto(Found::Live, 1, ip, false)
            .1
            .starts_with("입력할 것이 없습니다"));
        assert!(auto(Found::Live, 1, ip, true).1.contains("6자리"));
        assert!(auto(Found::Live, 2, None, false).1.contains("목록"));
        for (found, target) in [(Found::Live, None), (Found::Recent, ip)] {
            assert!(auto(found, 0, target, false).1.contains("시작"));
        }
        let typed = guide(Link::Idle, true, Found::Live, 1, None, true);
        assert!(typed.0.contains("포트 번호 불필요") && typed.1.contains("주소만"));
    }
}
