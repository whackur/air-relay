package com.whackur.airrelay;

import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.media.*;
import android.net.*;
import android.net.wifi.WifiManager;

import java.util.Locale;
import android.os.*;

import java.io.*;
import java.net.*;
import javax.net.ssl.*;

public final class RelayService extends Service {
    private final Handler ui = new Handler(Looper.getMainLooper());
    private static final String GUIDE = "PC에서 Air Relay를 열면 이 휴대폰을 자동으로 찾습니다.\n코드는 첫 연결이나 PC가 물어볼 때만 입력하세요.";
    private static final String STOP = "com.whackur.airrelay.STOP";
    private Session current;
    private PowerManager.WakeLock wake;
    volatile int gain = 100;
    volatile boolean muted;
    String status = "시작을 누르면 PC가 이 휴대폰을 찾습니다.", hint = GUIDE, address = "";
    final int[] lows = new int[100], highs = new int[100];
    int next, peak, displayedPeak;
    long clipUntil, nextMeter, frames;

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
    long started() { return active() ? current.started : 0; }
    String code() { return !active() ? "—" : started() == 0 ? current.pin : "연결됨"; }
    private void setStatus(String value) {
        if (status.equals(value)) return;
        status = value;
        if (active()) getSystemService(NotificationManager.class).notify(1, notification());
    }
    void controls(int value, boolean mute) {
        gain = value;
        muted = mute;
        if (started() != 0) streamingStatus();
    }
    private void streamingStatus() {
        setStatus(muted || gain == 0 ? "연결됨 · 무음 전송 중" : "연결됨 · 마이크 전송 중");
    }
    private void add(int low, int high, boolean clipped, long now) {
        lows[next] = low;
        highs[next] = high;
        next = (next + 1) % lows.length;
        frames++;
        peak = Math.max(peak, Math.max(-low, high));
        if (clipped) clipUntil = now + 1000;
        if (now >= nextMeter) {
            displayedPeak = peak;
            peak = 0;
            nextMeter = now + 100;
        }
    }

    // Only the resumed Activity calls this local binder path; intents cannot initiate recording.
    void begin() {
        if (active()) return;
        WifiLink link = wifi();
        if (link == null) { status = "사설 Wi-Fi에 연결한 뒤 다시 시도하세요."; return; }
        try {
            startService(new Intent(this, RelayService.class));
            status = "연결 준비 중…";
            startForeground(1, notification());
            wake = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "AirRelay:session");
            wake.acquire();
            current = new Session(link);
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
        if (old != null) old.cancel();
        if (wake != null && wake.isHeld()) wake.release();
        wake = null;
        stopForeground(STOP_FOREGROUND_REMOVE);
        hint = GUIDE;
        java.util.Arrays.fill(lows, 0);
        java.util.Arrays.fill(highs, 0);
        next = peak = displayedPeak = 0;
        frames = clipUntil = nextMeter = 0;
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

    private static final class WifiLink {
        final Network network;
        final LinkAddress link;
        WifiLink(Network network, LinkAddress link) { this.network = network; this.link = link; }
        boolean matches(WifiLink other) {
            return other != null && network.equals(other.network) && link.equals(other.link);
        }
    }

    @SuppressWarnings("deprecation")
    private WifiLink wifi() {
        ConnectivityManager cm = getSystemService(ConnectivityManager.class);
        for (Network network : cm.getAllNetworks()) {
            NetworkCapabilities caps = cm.getNetworkCapabilities(network);
            if (caps == null || !caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                    || !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)) continue;
            LinkProperties links = cm.getLinkProperties(network);
            if (links != null) for (LinkAddress link : links.getLinkAddresses())
                if (Wire.privateIp(link.getAddress())) return new WifiLink(network, link);
        }
        return null;
    }

    private final Runnable refresh = new Runnable() {
        public void run() {
            WifiLink wifi = wifi();
            address = (wifi == null ? "Wi-Fi에 연결되어 있지 않습니다" : "이 휴대폰 주소   " + wifi.link.getAddress().getHostAddress());
            if (current != null && !current.wifi.matches(wifi)) stopSession("Wi-Fi 연결이 변경되었습니다.");
            long now = SystemClock.elapsedRealtime();
            if (current != null && now > current.deadline)
                stopSession("응답 시간이 초과되었습니다. 다시 시작하세요.");
            ui.postDelayed(this, 1000);
        }
    };

    private final class Session extends Thread {
        final InetAddress ip;
        final String pin = Wire.code();
        volatile boolean stopped;
        volatile long deadline = Long.MAX_VALUE;
        volatile ServerSocket listener;
        volatile Socket peer;

        final WifiLink wifi;
        volatile Discovery discovery;
        volatile long started;
        volatile boolean waiting;

        Session(WifiLink wifi) {
            this.wifi = wifi;
            ip = wifi.link.getAddress();
        }

        private void manualOnly(String reason) {
            ui.post(() -> {
                if (current == this && waiting)
                    hint = ("자동 탐색 오류 · " + reason + "\nPC에서 직접 입력을 누르고 아래 주소만 넣으세요. 포트 번호는 필요 없습니다.");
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
                        hint = ((held == null ? "자동 탐색이 제한될 수 있습니다.\n" : "") + GUIDE);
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

        void cancel() {
            stopped = true;
            stopDiscovery();
            interrupt();
            // Closing the underlying TCP socket also unblocks a stalled TLS write.
            new Thread(() -> {
                try { if (peer != null) peer.close(); } catch (IOException ignored) {}
                try { if (listener != null) listener.close(); } catch (IOException ignored) {}
            }).start();
        }

        void show(String message) {
            ui.post(() -> { if (current == this) setStatus(message); });
        }

        public void run() {
            String result = "PC 연결이 종료되었습니다.";
            try (ServerSocket server = new ServerSocket()) {
                listener = server;
                if (stopped) return;
                server.setReuseAddress(true);
                server.bind(new InetSocketAddress(ip, Wire.PORT), 1);
                if (stopped) return;
                waiting = true;
                show("PC 연결 대기 중 · 마이크 꺼짐");
                startDiscovery();
                while (!stopped) {
                    try (Socket raw = server.accept()) {
                        peer = raw;
                        if (stopped || !Wire.privateIp(raw.getInetAddress())) continue;
                        stopDiscovery();
                        raw.setTcpNoDelay(true);
                        deadline = SystemClock.elapsedRealtime() + 6000;
                        show("PC 인증 중 · 마이크 꺼짐");
                        try (InputStream pem = getAssets().open("pc-cert.pem");
                             SSLSocket tls = Wire.authenticate(raw, pem, 5000, Build.VERSION.SDK_INT >= 29)) {
                            if (stopped) return;
                            OutputStream out = tls.getOutputStream();
                            if (Build.VERSION.SDK_INT >= 29 && Wire.V2.equals(tls.getApplicationProtocol()))
                                Wire.headerV2(out, pin, identity(getSharedPreferences("pairing", MODE_PRIVATE)));
                            else Wire.header(out, pin);
                            capture(out);
                            return;
                        }
                    }
                }
            } catch (SSLHandshakeException e) { result = "PC 인증 실패 · 인증서를 확인하세요."; }
              catch (SocketTimeoutException e) { result = "PC 인증 시간이 초과되었습니다."; }
              catch (BindException e) { result = "이전 연결을 정리하는 중입니다. 잠시 뒤 다시 시작하세요."; }
              catch (SecurityException | IllegalStateException | IllegalArgumentException e) { result = "마이크를 사용할 수 없습니다. 권한과 다른 앱을 확인하세요."; }
              catch (Exception e) { result = "연결 오류 · Wi-Fi와 PC를 확인하고 다시 시작하세요."; }
            finally {
                stopDiscovery();
                String message = result;
                ui.post(() -> { if (current == this) stopSession(message); });
            }
        }

        private void capture(OutputStream out) throws Exception {
            int mono = AudioFormat.CHANNEL_IN_MONO, format = AudioFormat.ENCODING_PCM_16BIT;
            int min = AudioRecord.getMinBufferSize(Wire.RATE, mono, format);
            if (min <= 0) throw new IllegalStateException();
            if (stopped) return;
            AudioRecord mic = new AudioRecord(MediaRecorder.AudioSource.MIC, Wire.RATE, mono, format,
                    Math.max(min, Wire.SAMPLES * 8));
            try {
                if (stopped) return;
                mic.startRecording();
                if (mic.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING) throw new IllegalStateException();
                AudioLevel level = new AudioLevel();
                short[] pcm = new short[Wire.SAMPLES];
                byte[] bytes = new byte[pcm.length * 2];
                int used = 0;
                while (!stopped) {
                    int n = mic.read(pcm, used, pcm.length - used, AudioRecord.READ_NON_BLOCKING);
                    if (n < 0) throw new IllegalStateException();
                    if (n == 0) { Thread.sleep(4); continue; }
                    used += n;
                    if (used == pcm.length && !stopped) {
                        level.apply(pcm, gain, muted);
                        if (stopped) return;
                        Wire.frame(out, pcm, bytes);
                        long now = SystemClock.elapsedRealtime();
                        deadline = now + 4000;
                        if (started == 0) {
                            started = now;
                            ui.post(() -> {
                                if (current != this) return;
                                streamingStatus();
                                hint = ("전송을 마치려면 종료를 누르세요.");
                            });
                        }
                        int low = level.low, high = level.high;
                        boolean clipped = level.clipped;
                        ui.post(() -> {
                            if (current == this) add(low, high, clipped, now);
                        });
                        used = 0;
                    }
                }
            } finally {
                try { if (mic.getRecordingState() == AudioRecord.RECORDSTATE_RECORDING) mic.stop(); }
                finally { mic.release(); }
            }
        }
    }
}
