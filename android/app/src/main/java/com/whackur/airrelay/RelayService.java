package com.whackur.airrelay;

import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.net.*;
import android.net.wifi.WifiManager;
import android.os.*;

import java.io.*;
import java.net.*;
import javax.net.ssl.*;

public final class RelayService extends Service implements Microphone.Gain {
    static final String IDLE = "시작을 누르면 PC가 이 휴대폰을 찾습니다.";
    private static final int NOTIFICATION = 1, TLS_TIMEOUT_MS = 5000, HANDSHAKE_LIMIT_MS = 6000, FRAME_TIMEOUT_MS = 10_000,
            TICK_MS = 1000, RETRY_LIMIT_MS = 120_000, GOODBYE_MS = 500, LINK_GRACE_TICKS = 3;
    private static final String WAITING_AGAIN = "연결이 끊겼습니다 · 다시 기다리는 중 · 마이크 꺼짐";
    private final Handler ui = new Handler(Looper.getMainLooper());
    private static final String GUIDE = "PC에서 Air Relay를 열면 이 휴대폰을 자동으로 찾습니다.\n코드는 첫 연결이나 PC가 물어볼 때만 입력하세요.";
    private static final String STOP = "com.whackur.airrelay.STOP";
    private Session current;
    /** Set while an interrupted session may still be continued by the same PC. */
    private long retryUntil;
    private int missingLink;
    private String lossReason = "";
    private PowerManager.WakeLock wake;
    volatile int gain = 100;
    volatile boolean muted;
    String status = IDLE, hint = GUIDE, address = "";
    final LevelHistory levels = new LevelHistory();

    final class Local extends Binder {
        RelayService service() { return RelayService.this; }
    }
    private final Local binder = new Local();
    @Override public IBinder onBind(Intent intent) { return binder; }
    @Override public void onCreate() {
        super.onCreate();
        getSystemService(NotificationManager.class).createNotificationChannel(
                new NotificationChannel("relay", "마이크 연결", NotificationManager.IMPORTANCE_LOW));
        refresh.run();
    }
    @Override public int onStartCommand(Intent intent, int flags, int id) {
        if (intent != null && STOP.equals(intent.getAction())) stopSession("종료했습니다.");
        if (!active()) stopSelf(id);
        return START_NOT_STICKY;
    }
    @Override public void onDestroy() {
        finishSession();
        ui.removeCallbacksAndMessages(null);
        super.onDestroy();
    }

    private Notification notification() {
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP), PendingIntent.FLAG_IMMUTABLE);
        PendingIntent stop = PendingIntent.getService(this, 1, new Intent(this, RelayService.class)
                .setAction(STOP), PendingIntent.FLAG_IMMUTABLE);
        Notification.Builder builder = new Notification.Builder(this, "relay")
                .setSmallIcon(android.R.drawable.ic_btn_speak_now).setContentTitle("Air Relay")
                .setContentText(status).setContentIntent(open).setOnlyAlertOnce(true).setOngoing(true)
                .addAction(new Notification.Action.Builder(null, "종료", stop).build());
        if (Build.VERSION.SDK_INT >= 31) builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        return builder.build();
    }

    boolean active() { return current != null; }
    long started() { return active() && !current.stopped ? current.started : 0; }
    String code() { return !active() ? "—" : started() == 0 ? current.pin : "연결됨"; }
    private void setStatus(String value) {
        if (status.equals(value)) return;
        status = value;
        if (active()) getSystemService(NotificationManager.class).notify(NOTIFICATION, notification());
    }
    @Override public int percent() { return gain; }
    @Override public boolean muted() { return muted; }
    void controls(int value, boolean mute) {
        gain = value;
        muted = mute;
        if (started() != 0) streamingStatus();
    }
    private void streamingStatus() {
        setStatus(muted || gain == 0 ? "연결됨 · 무음 전송 중" : "연결됨 · 마이크 전송 중");
    }
    // Only the resumed Activity calls this local binder path; intents cannot initiate recording.
    void begin() {
        if (active()) return;
        WifiLink link = WifiLink.find(getSystemService(ConnectivityManager.class));
        if (link == null) { status = "사설 Wi-Fi에 연결한 뒤 다시 시도하세요."; return; }
        try {
            startService(new Intent(this, RelayService.class));
            status = "연결 준비 중…";
            startForeground(NOTIFICATION, notification());
            wake = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "AirRelay:session");
            wake.acquire();
            missingLink = 0;
            current = new Session(link, Wire.code(), false);
            current.start();
        } catch (RuntimeException denied) {
            stopSession("시작할 수 없습니다. 마이크와 알림 권한을 확인하세요.");
        }
    }
    void stopSession(String message) {
        status = message;
        finishSession();
        stopSelf();
    }
    private void finishSession() {
        Session old = current;
        current = null;
        retryUntil = 0;
        lossReason = "";
        if (old != null) old.cancel(true);
        if (wake != null && wake.isHeld()) wake.release();
        wake = null;
        stopForeground(STOP_FOREGROUND_REMOVE);
        hint = GUIDE;
        levels.clear();
    }

    /** Keeps the service alive with the microphone off if sound was already flowing. */
    private void lost(String message) {
        if (current.stopped) return;
        long now = SystemClock.elapsedRealtime();
        if (current.started != 0) retryUntil = now + RETRY_LIMIT_MS;
        if (now >= retryUntil) { stopSession(message); return; }
        lossReason = "끊긴 이유 · " + message + "\n";
        current.cancel(false);
        levels.clear();
        setStatus(WAITING_AGAIN);
        hint = lossReason + GUIDE;
    }
    private void check(WifiLink wifi) {
        long now = SystemClock.elapsedRealtime();
        // A working stream may outlive a short gap in the system's view of the network.
        missingLink = current.wifi.matches(wifi) ? 0 : missingLink + 1;
        boolean expired = retryUntil != 0 && now > retryUntil;
        if (current.stopped) {
            if (expired) stopSession("PC와 다시 연결되지 않아 종료했습니다.");
            else if (wifi != null) {
                // The same code lets a PC continue that has not registered this phone.
                missingLink = 0;
                current = new Session(wifi, current.pin, true);
                current.start();
            }
        } else if (missingLink >= (started() == 0 ? 1 : LINK_GRACE_TICKS)) lost("Wi-Fi 연결이 변경되었습니다.");
        else if (now > current.deadline) lost("응답 시간이 초과되었습니다. 다시 시작하세요.");
        else if (expired && current.deadline == Long.MAX_VALUE) stopSession("PC와 다시 연결되지 않아 종료했습니다.");
    }

    private static synchronized byte[] identity(SharedPreferences prefs) throws IOException {
        String saved = prefs.getString("device", null);
        if (saved != null) return java.util.Base64.getDecoder().decode(saved);
        byte[] value = new byte[32];
        new java.security.SecureRandom().nextBytes(value);
        if (!prefs.edit().putString("device", java.util.Base64.getEncoder().encodeToString(value)).commit())
            throw new IOException("Device storage unavailable");
        return value;
    }

    private final Runnable refresh = new Runnable() {
        public void run() {
            WifiLink wifi = WifiLink.find(getSystemService(ConnectivityManager.class));
            address = wifi == null ? "Wi-Fi에 연결되어 있지 않습니다" : "이 휴대폰 주소   " + wifi.link.getAddress().getHostAddress();
            if (current != null) check(wifi);
            ui.postDelayed(this, TICK_MS);
        }
    };

    private final class Session extends Thread {
        final InetAddress ip;
        final String pin;
        final boolean resumed;
        volatile boolean stopped, goodbye;
        volatile long deadline = Long.MAX_VALUE;
        volatile ServerSocket listener;
        volatile Socket peer;

        final WifiLink wifi;
        volatile Discovery discovery;
        volatile long started;
        volatile boolean waiting;

        Session(WifiLink wifi, String pin, boolean resumed) {
            this.wifi = wifi;
            this.pin = pin;
            this.resumed = resumed;
            ip = wifi.link.getAddress();
        }

        private void manualOnly(String reason) {
            ui.post(() -> {
                if (current == this && waiting)
                    hint = "자동 탐색 오류 · " + reason + "\nPC에서 직접 입력을 누르고 아래 주소만 넣으세요. 포트 번호는 필요 없습니다.";
            });
        }

        private WifiManager.MulticastLock optionalLock() {
            try {
                WifiManager manager = getApplicationContext().getSystemService(WifiManager.class);
                WifiManager.MulticastLock lock = manager.createMulticastLock("AirRelay:discovery");
                lock.setReferenceCounted(false);
                lock.acquire();
                return lock;
            } catch (RuntimeException unavailable) {
                // Unicast and some Wi-Fi broadcasts still work without multicast privileges.
                return null;
            }
        }

        private void startDiscovery() {
            DatagramSocket socket;
            boolean vpn;
            try {
                ConnectivityManager cm = getSystemService(ConnectivityManager.class);
                Network active = cm.getActiveNetwork();
                NetworkCapabilities caps = cm.getNetworkCapabilities(active);
                // A VPN may forbid explicit network selection but permit local Wi-Fi routes.
                vpn = caps != null && caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN);
                socket = Discovery.open(Discovery.PORT, wifi.network::bindSocket,
                        () -> wifi.network.equals(active) || vpn);
            } catch (IOException | RuntimeException unavailable) {
                manualOnly("UDP 열기 · " + (unavailable instanceof SocketException
                        ? unavailable.getMessage() : unavailable.getClass().getSimpleName()));
                return;
            }
            WifiManager.MulticastLock held = optionalLock();
            discovery = new Discovery(socket, ip, wifi.link.getPrefixLength(), vpn,
                    () -> { if (held != null) releaseLock(held); }, () -> manualOnly("UDP 송수신"));
            if (stopped) stopDiscovery();
            else {
                discovery.start();
                ui.post(() -> {
                    if (current == this && waiting && !socket.isClosed())
                        hint = (held == null ? "자동 탐색이 제한될 수 있습니다.\n" : "") + lossReason + GUIDE;
                });
            }
        }

        private void releaseLock(WifiManager.MulticastLock lock) {
            try { if (lock.isHeld()) lock.release(); } catch (RuntimeException ignored) {}
        }

        private void stopDiscovery() {
            waiting = false;
            Discovery task = discovery;
            if (task != null) task.close();
        }

        /** A proper TLS end tells the PC that the user stopped; anything else makes it reconnect. */
        void cancel(boolean byUser) {
            goodbye = byUser && started != 0;
            stopped = true;
            stopDiscovery();
            interrupt();
            // Closing the underlying TCP socket also unblocks a stalled TLS write.
            new Thread(() -> {
                try { if (listener != null) listener.close(); } catch (IOException ignored) {}
                if (goodbye) SystemClock.sleep(GOODBYE_MS);
                try { if (peer != null) peer.close(); } catch (IOException ignored) {}
            }).start();
        }

        void show(String message) {
            ui.post(() -> { if (current == this) setStatus(message); });
        }

        public void run() {
            String result = "PC 연결이 종료되었습니다.";
            boolean fatal = false;
            try (ServerSocket server = new ServerSocket()) {
                listener = server;
                if (stopped) return;
                server.setReuseAddress(true);
                server.bind(new InetSocketAddress(ip, Wire.PORT), 1);
                if (stopped) return;
                waiting = true;
                show(resumed ? WAITING_AGAIN : "PC 연결 대기 중 · 마이크 꺼짐");
                startDiscovery();
                while (!stopped) {
                    try (Socket raw = server.accept()) {
                        peer = raw;
                        if (stopped || !Wire.privateIp(raw.getInetAddress())) continue;
                        stopDiscovery();
                        raw.setTcpNoDelay(true);
                        deadline = SystemClock.elapsedRealtime() + HANDSHAKE_LIMIT_MS;
                        show("PC 인증 중 · 마이크 꺼짐");
                        try (InputStream pem = getAssets().open("pc-cert.pem");
                             SSLSocket tls = Wire.authenticate(raw, pem, TLS_TIMEOUT_MS, Build.VERSION.SDK_INT >= 29)) {
                            if (stopped) return;
                            OutputStream out = tls.getOutputStream();
                            if (Build.VERSION.SDK_INT >= 29 && Wire.V2.equals(tls.getApplicationProtocol()))
                                Wire.headerV2(out, pin, identity(getSharedPreferences("pairing", MODE_PRIVATE)));
                            else Wire.header(out, pin);
                            try { capture(out); }
                            catch (IOException | InterruptedException broken) {
                                if (!goodbye) raw.close();
                                throw broken;
                            }
                            if (!goodbye) raw.close();
                            return;
                        }
                    }
                }
            } catch (SSLHandshakeException e) { result = "PC 인증 실패 · 인증서를 확인하세요."; }
              catch (SocketTimeoutException e) { result = "PC 인증 시간이 초과되었습니다."; }
              catch (BindException e) { result = "이전 연결을 정리하는 중입니다. 잠시 뒤 다시 시작하세요."; }
              catch (SecurityException | IllegalStateException | IllegalArgumentException e) {
                  result = "마이크를 사용할 수 없습니다. 권한과 다른 앱을 확인하세요.";
                  fatal = true;
              }
              catch (Exception e) { result = "연결 오류 · Wi-Fi와 PC를 확인하고 다시 시작하세요."; }
            finally {
                stopDiscovery();
                String message = result;
                boolean end = fatal;
                ui.post(() -> {
                    if (current != this) return;
                    if (end) stopSession(message); else lost(message);
                });
            }
        }

        private void capture(OutputStream out) throws Exception {
            Microphone.stream(out, RelayService.this, () -> stopped, (level, now) -> {
                deadline = now + FRAME_TIMEOUT_MS;
                if (started == 0) {
                    started = now;
                    ui.post(() -> {
                        if (current != this || stopped) return;
                        retryUntil = 0;
                        streamingStatus();
                        hint = "전송을 마치려면 종료를 누르세요.";
                    });
                }
                int low = level.low, high = level.high;
                boolean clipped = level.clipped;
                ui.post(() -> {
                    if (current == this && !stopped) levels.add(low, high, clipped, now);
                });
            });
        }
    }
}
