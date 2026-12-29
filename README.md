# Air Relay

Android 휴대폰을 Windows의 Wi-Fi 마이크로 사용합니다. 하나의 저장소에서 두 앱을 독립적으로 빌드합니다. 광고, 로그인, 녹음 파일, 중계 서버가 없습니다.

| 폴더 | 역할 | 환경 |
| --- | --- | --- |
| `android/` | 휴대폰 마이크 송신 | Android Studio / Gradle |
| `windows/` | PC 수신 및 가상 오디오 출력 | Rust / Cargo / WASAPI |

## 사용

1. PC와 휴대폰을 같은 신뢰할 수 있는 LAN에 연결하고, PC에는 별도 [VB-CABLE](https://vb-audio.com/Cable/) 드라이버를 설치합니다. 드라이버는 이 프로젝트에 포함되지 않습니다. 기본 스피커가 CABLE Input으로 바뀌었다면 실제 스피커로 복구합니다.
2. 휴대폰에서 Air Relay를 열고 마이크와 알림을 허용한 다음 시작합니다. 앱을 전환하거나 화면을 잠가도 서비스가 세션을 유지합니다. 전송을 끝내려면 앱 또는 알림에서 종료하세요. Wi-Fi가 끊기거나 앱을 강제 종료하면 다시 시작해야 합니다.
3. PC에서 `AirRelay.exe`를 실행합니다. 자동 탐색으로 찾은 주소와 휴대폰 화면을 대조하세요. 마지막 성공 주소는 현재 연결을 보장하지 않습니다. 필요하면 IPv4를 직접 입력합니다. 처음에는 휴대폰의 6자리 코드를 입력하고 연결합니다. 양쪽 모두 새 버전이고 Android 10 이상이면 다음부터는 등록한 휴대폰에 한해 코드 칸을 비우고 연결할 수 있습니다. 앱 데이터나 등록 정보를 삭제하면 다시 등록하세요.
4. Hermes Web 등에서 마이크로 **Air Relay**를 선택합니다. 새 PC에서는 Windows 소리 설정에서 녹음 장치 **CABLE Output**의 이름을 **Air Relay**로 변경하세요. PC 앱은 **CABLE Input**으로만 재생합니다. 다른 앱에서 이 장치로 재생하는 소리도 입력에 합쳐질 수 있습니다.

## 빌드

Windows에서 OpenSSL을 PATH에 두고 PowerShell에서 `./setup.ps1`을 실행하세요. 개인키는 `%USERPROFILE%/.air-relay/` 밖으로 내보내지 않습니다. 공개 인증서만 루트 `pc-cert.pem`에 복사합니다. 다른 PC로 옮겨 새 인증서를 만들면 Android 앱도 다시 빌드해야 합니다.

- Windows: `cd windows`, `cargo test --locked`, `cargo build --release --locked`. 실행 파일은 `target/release/air-relay.exe`입니다.
- Android: `android/`를 Android Studio에서 엽니다. APK에는 이 PC의 공개 인증서가 포함됩니다.

## 음량과 파형

처음에는 양쪽 모두 100%로 두고 평소 목소리로 말합니다. 휴대폰은 송신 음량, PC는 가상 마이크로 보내는 음량을 조절하므로 두 배율이 곱해집니다. 휴대폰에서 이미 소리가 깨지면 PC에서 줄여도 복원되지 않습니다. 휴대폰 음량부터 낮추세요. 전송 자체를 끝내려면 음소거가 아닌 종료를 누릅니다.

## 통합 테스트

VB-CABLE을 사용하는 다른 프로그램의 녹음과 통화를 먼저 중지하세요. 루트에서 `uv run --no-project --with numpy --with sounddevice python tests/cable.py`를 실행합니다. JVM에서 Android 송신 코드를 사용해 950 Hz 시험음을 로컬 TLS로 보내고 Rust 수신기와 실제 CABLE Output을 거친 양쪽 채널을 검사합니다. 실기기의 Wi-Fi나 마이크 권한을 검증하는 테스트는 아닙니다.

`python tests/pair.py`는 가상 마이크를 사용하지 않고 JVM 송신기와 Rust 수신기를 로컬로 연결해 새 코드로 바뀐 두 번째 세션에서 기기 등록을 재사용하는지 확인합니다.

## 연결 규약

TLS ALPN `airrelay/2` 협상 시 `WM02`, 6자리 코드, 설치별 난수 32바이트, PCM 순으로 보냅니다. 식별값은 암호화된 연결 안에서만 전달하며 PC는 해시만 기억합니다. 구버전과 연결할 때는 다음 형식을 사용합니다.

자동 탐색은 UDP 49383에서 `AIRRELAY/1 DISCOVER `와 16자리 소문자 16진수 요청값을 보내고 `AIRRELAY/1 READY `와 같은 요청값을 받습니다. 코드는 탐색 패킷에 넣지 않습니다. 탐색은 주소 후보만 찾을 뿐 기기를 인증하지 않습니다. 브로드캐스트가 제한된 환경에서는 수동 연결을 사용합니다.

PC가 휴대폰 TCP 49382로 접속하지만 TLS 서버는 PC입니다. 휴대폰이 PC 인증서를 검사합니다. TLS 안에서 송신기는 `WM01`, 여섯 자리 ASCII 코드, 48 kHz 모노 PCM16 LE를 순서대로 보냅니다. PC가 코드를 확인한 뒤 20 ms 단위로 읽어 스테레오로 복제합니다. PC의 재생 대기열이 120 ms를 초과하면 오래된 샘플을 버립니다. 코드는 기기 식별 보조 수단이며 클라이언트 인증서를 대체하는 강한 인증은 아닙니다. 인터넷에 포트를 열지 마세요.
