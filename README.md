<p align="center"><img src="icon/air-relay.svg" alt="Air Relay icon" width="128"></p>

# Air Relay

**Use an Android phone as a Wi-Fi microphone for Windows. Free and open source under the [MIT License](LICENSE).**

No price, subscription, ads, account, time limit or relay server. Everyone may use, change and redistribute it, including for commercial work. Nothing is recorded, and sound travels only between your phone and your PC over an encrypted connection. The VB-CABLE driver it plays into is a separate product with its own license.

## Why Air Relay

It does one job with few choices: press **Start** on the phone and **Connect microphone** on the PC. The PC finds the phone by itself, you never enter a port, and a registered phone needs no code the next time.

| | Air Relay | [WO Mic](https://play.google.com/store/apps/details?id=com.wo.voice2) | [AudioRelay](https://play.google.com/store/apps/details?id=com.azefsw.audioconnect) | [AndroidMic](https://github.com/teamclouday/AndroidMic) |
| --- | --- | --- | --- | --- |
| Price | Free, nothing to buy | Free with in-app purchases | Free with in-app purchases | Free |
| Ads in the phone app | None | Yes | Yes, removed by Premium | None mentioned |
| Microphone time limit | None | None mentioned | Yes, removed by Premium | None mentioned |
| License | MIT | No open source license listed | No open source license listed | GPL-3.0 |
| Focus | Wi-Fi microphone for Windows | Microphone for a PC | Microphone and speaker streaming | Wi-Fi and USB, adjustable audio format, Windows, macOS and Linux |

Based on the linked pages as of January 2027. Check them for current terms.

The others may suit you better if you need USB, another operating system or an app ready to install from a store. Air Relay supports only Wi-Fi and Windows, and you [build the Android app once](#build) because it trusts only your own PC.

## Repository

Two apps are built independently.

| Folder | Role | Environment |
| --- | --- | --- |
| `android/` | Sends the phone microphone | Android Studio / Gradle |
| `windows/` | Receives on the PC and plays into a virtual audio device | Rust / Cargo / WASAPI |

## Usage

1. Connect the PC and the phone to the same trusted LAN, and install the separate [VB-CABLE](https://vb-audio.com/Cable/) driver on the PC. The driver is not part of this project. If the default speaker changed to CABLE Input, set it back to your real speaker.
2. Open Air Relay on the phone, allow the microphone and notifications, and press **Start**. The service keeps the session while you switch apps or lock the screen. To finish, press **Stop** in the app or the notification. If the connection drops while sending, the phone turns the microphone off and waits up to two minutes for the PC, so you do not need to start again. Start again if you force-stopped the app or the two minutes have passed.
3. Run `AirRelay.exe` on the PC. It finds the phone and fills in the address. Then follow the on-screen guide and press **Connect microphone**. You never enter a port number.
   - Enter the 6-digit code shown on the phone for the first connection only. If both apps are current and the phone runs Android 10 or later, the phone is registered and the code field no longer appears.
   - To connect a different phone, press **Enter code**. **Unregister** clears the remembered phone and the recent address.
   - If the phone is not found automatically, press **Type address** and enter only the address shown on the phone.
   - When "The phone is not responding yet" appears, the address shown is the last one that worked and does not guarantee a connection now.
4. Choose **Air Relay** as the microphone in your browser or call app. On a new PC, rename the recording device **CABLE Output** to **Air Relay** in the Windows sound settings. The PC app plays only into **CABLE Input**. Sound that other apps play into this device can be mixed into the input.

The gear button at the top right of the phone app opens the settings. Screen rotation can be automatic, locked to portrait or locked to landscape, and the change applies immediately. Automatic follows the rotation setting of the phone. Rotating the screen does not end the session. The phone app is shown in Korean when the phone language is Korean and in English otherwise.

Minimizing the PC app removes the window from the taskbar and leaves a tray icon at the bottom right. The connection stays on. Click the icon to reopen the window, or right-click it to open or quit. The X button of the window quits the app. The gear button at the top right opens the settings: language (system default, Korean, English, Japanese, Simplified Chinese), mute key, start with Windows, and hide to tray when closed. Changes apply immediately. When started with Windows, the app begins in the tray without a window. Launching the app again while it is hidden reopens the existing window. If you cannot see the icon, press `^` in the tray to look among the hidden icons.

If the connection drops while sending, the PC app keeps reconnecting for up to two minutes. It does not reconnect after you press Stop on the phone. While the Air Relay window is not in front, Windows notifications report only interruptions longer than 15 seconds, recovery from them, and the end of the session. On an unstable network, interruptions are reported at most once every 10 minutes. The time and reason of each interruption are written to `%USERPROFILE%/.air-relay/connection.log`. Addresses, codes and sound are never recorded.

The mute key works while you use other apps and defaults to Ctrl+Alt+M. In the settings you can change it to Pause or Scroll Lock, or turn it off. The tray icon turns red while muted.

## Build

On Windows, put OpenSSL on PATH and run `./setup.ps1` in PowerShell. The private key never leaves `%USERPROFILE%/.air-relay/`. Only the public certificate is copied to `pc-cert.pem` in the repository root. If you move to another PC and create a new certificate, rebuild the Android app as well.

- Windows: `cd windows`, `cargo test --locked`, `cargo build --release --locked`. The executable is `target/release/air-relay.exe`.
- Android: open `android/` in Android Studio. The APK contains the public certificate of this PC.

## Releases

Push a tag such as `v0.1.1` on a commit where both apps have that version. GitHub Actions then tests, builds and publishes the release. A release contains only the Windows executable and the license notices. The Android app embeds the public certificate of the PC it connects to, so even when you use the released executable you need to create a certificate with `setup.ps1` and build the APK yourself.

## Icons

The icon sources are the SVG files in `icon/`. After changing them, run `uv run --no-project --with resvg-py --with pillow python icon/build.py` to rebuild the `.ico` files in `windows/`, and edit `res/drawable/ic_launcher_*.xml` on Android to match.

## Volume and waveform

Start with both sides at 100% and speak in your normal voice. The phone controls the volume it sends and the PC controls the volume it passes to the virtual microphone, so the two factors multiply. Sound that is already distorted on the phone cannot be restored by lowering the PC volume. Lower the phone volume first. To end sending altogether, press Stop rather than Mute.

**Noise removal** makes the PC reduce background sounds such as keyboards and fans. You can switch it during a connection, and it adds about 10 ms. It does not remove the voices of people nearby very well. Combined with the noise suppression of a browser or call app it can muffle your voice, so turn on only one of them. It uses [nnnoiseless](https://github.com/jneem/nnnoiseless) (BSD-3-Clause), a port of RNNoise, so include its license notice when you distribute the executable.

## Integration tests

First stop recordings and calls in other programs that use VB-CABLE. Run `uv run --no-project --with numpy --with sounddevice python tests/cable.py` from the repository root. It uses the Android sending code on the JVM to send a 950 Hz tone over local TLS, and checks both channels after they pass through the Rust receiver and the real CABLE Output. It does not verify Wi-Fi or microphone permissions on a real phone.

`python tests/pair.py` does not use the virtual microphone. It connects the JVM sender to the Rust receiver locally and checks that a second session with a new code reuses the device registration.

## Protocol

When TLS ALPN negotiates `airrelay/2`, the phone sends `WM02`, the 6-digit code, 32 random bytes unique to the installation, and then PCM. The identifier travels only inside the encrypted connection and the PC remembers only its hash. Connections with older versions use the format below.

For automatic discovery, the PC sends `AIRRELAY/1 DISCOVER ` followed by a 16-digit lowercase hexadecimal request value over UDP 49383, and receives `AIRRELAY/1 READY ` followed by the same value. Discovery packets never contain the code. Discovery only finds candidate addresses and does not authenticate a device. Connect manually where broadcasts are restricted.

The PC connects to TCP 49382 on the phone, but the PC is the TLS server. The phone verifies the PC certificate. Inside TLS, the sender sends `WM01`, a six-digit ASCII code and 48 kHz mono PCM16 LE in that order. After checking the code, the PC reads 20 ms at a time and duplicates it to stereo. When the PC playback queue exceeds 120 ms, old samples are dropped. The phone sends TLS `close_notify` only when the user stops or the microphone is unavailable. Without that signal the PC reconnects. The code helps identify a device and is not strong authentication that replaces a client certificate. Do not open these ports to the internet.

## License

[MIT](LICENSE)
