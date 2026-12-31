package com.whackur.airrelay;
import java.io.*;
import java.net.*;
import java.util.*;
import javax.net.ssl.*;
import java.security.*;

public class Test {
    public static void main(String[] args) throws Exception {
        assert Wire.RATE == 48000 && Wire.SAMPLES == 960;
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        assert Wire.code().matches("[0-9]{6}");
        Wire.header(out, "012345");
        short[] samples = new short[960];
        samples[0] = -2;
        samples[959] = 0x1234;
        Wire.frame(out, samples, new byte[1920]);
        byte[] b = out.toByteArray();
        assert b.length == 1930 && new String(b, 0, 10, "US-ASCII").equals("WM01012345");
        assert b[10] == -2 && b[11] == -1 && b[1928] == 52 && b[1929] == 18;
        out.reset();
        byte[] id = new byte[32];
        new SecureRandom().nextBytes(id);
        Wire.headerV2(out, "012345", id);
        Wire.frame(out, samples, new byte[1920]);
        byte[] v2 = out.toByteArray();
        assert new String(v2, 0, 10, "US-ASCII").equals("WM02012345");
        assert Arrays.equals(id, Arrays.copyOfRange(v2, 10, 42));
        assert Arrays.equals(v2, 42, v2.length, b, 10, b.length);
        System.out.println("WM01/WM02 PCM OK");
        AudioLevel level = new AudioLevel();
        short[] wave = {-20000, 19000, -100, 50};
        level.apply(wave, 200, false);
        assert Arrays.equals(wave, new short[]{-32768,32767,-200,100});
        assert level.low == -32768 && level.high == 32767 && level.clipped;
        level.apply(wave, 50, false);
        assert level.peak() == 16384 && !level.clipped;
        level.apply(wave, 100, false);
        assert Arrays.equals(wave, new short[]{-16384,16383,-100,50});
        Arrays.fill(samples, (short)20000);
        level.apply(samples, 200, true);
        out.reset();
        Wire.frame(out, samples, new byte[1920]);
        assert Arrays.equals(out.toByteArray(), new byte[1920]);
        assert level.peak() == 0 && !level.clipped;
        level.apply(wave, 0, false);
        assert Arrays.equals(wave, new short[4]);
        System.out.println("Gain, clipping, waveform and mute OK");
        assert Wire.PORT == 49382;
        for (String ip : new String[]{"10.1.2.3", "192.168.1.2", "172.31.0.1"})
            assert Wire.privateIp(InetAddress.getByName(ip));
        for (String ip : new String[]{"8.8.8.8", "127.0.0.1", "172.32.0.1", "::1", "0.0.0.0"})
            assert !Wire.privateIp(InetAddress.getByName(ip));
        System.out.println("LAN OK");
        InetAddress phone = InetAddress.getByName("192.168.2.4");
        InetAddress pcIp = InetAddress.getByName("192.168.3.5");
        assert Discovery.allowed(phone, 23, pcIp);
        assert !Discovery.allowed(phone, 24, pcIp);
        for (String bad : new String[]{"192.168.3.255", "192.168.2.0", "192.168.2.4", "::1", "8.8.8.8"})
            assert !Discovery.allowed(phone, 23, InetAddress.getByName(bad));
        String query = "AIRRELAY/1 DISCOVER 0123456789abcdef";
        byte[] data = query.getBytes("US-ASCII");
        DatagramPacket request = new DatagramPacket(data, data.length, pcIp, 54321);
        DatagramPacket reply = Discovery.reply(phone, 23, request);
        assert reply.getSocketAddress().equals(request.getSocketAddress());
        assert new String(reply.getData(), "US-ASCII").equals("AIRRELAY/1 READY 0123456789abcdef");
        assert Discovery.reply(phone, 24, request) == null;
        for (String bad : new String[]{query + "\n", query + "0", query.substring(1), query.toUpperCase(Locale.ROOT),
                query.replace('f', 'g'), query.replace('1','2'), query.replace('e','é')}) {
            request.setData(bad.getBytes("ISO-8859-1"));
            assert Discovery.reply(phone, 23, request) == null;
        }
        InetAddress loop = InetAddress.getByName("127.0.0.1");
        assert Discovery.routesVia(loop, loop, 54321);
        assert !Discovery.routesVia(phone, loop, 54321);
        System.out.println("Discovery protocol and subnet OK");
        // A platform network hint must never auto-bind the listener to an ephemeral port.
        try (DatagramSocket ready = Discovery.open(0, socket -> {
            assert socket.isBound();
            throw new AssertionError("do not bind default Wi-Fi");
        }, () -> true)) {
            assert ready.isBound() && !ready.isClosed();
            try (DatagramSocket peer = new DatagramSocket()) {
                peer.send(new DatagramPacket(data, data.length, InetAddress.getByName("127.0.0.1"), ready.getLocalPort()));
                ready.setSoTimeout(1500);
                ready.receive(new DatagramPacket(new byte[128], 128));
            }
        }
        try {
            Discovery.open(0, socket -> { throw new SocketException(); }, () -> false).close();
            throw new AssertionError("must not fall back onto another network");
        } catch (SocketException expected) {}
        List<DatagramSocket> attempts = new ArrayList<>();
        try (DatagramSocket recovered = Discovery.open(0, socket -> {
            attempts.add(socket);
            if (attempts.size() == 1) throw new SocketException("temporary network failure");
        }, () -> false)) {
            assert attempts.size() == 2 && attempts.get(0).isClosed();
            assert attempts.get(1) == recovered && recovered.getLocalPort() > 0;
            try (DatagramSocket peer = new DatagramSocket()) {
                peer.send(new DatagramPacket(data, data.length, InetAddress.getByName("127.0.0.1"), recovered.getLocalPort()));
                recovered.setSoTimeout(1500);
                recovered.receive(new DatagramPacket(new byte[128], 128));
            }
        }
        System.out.println("Bound UDP listener and Wi-Fi fallback OK");
        DatagramSocket udp = new DatagramSocket(0, InetAddress.getLoopbackAddress());
        java.util.concurrent.atomic.AtomicInteger releases = new java.util.concurrent.atomic.AtomicInteger();
        Discovery listenerTask = new Discovery(udp, phone, 23, false, releases::incrementAndGet,
                () -> releases.addAndGet(100));
        listenerTask.start();
        listenerTask.close();
        listenerTask.close();
        listenerTask.join(1000);
        assert udp.isClosed() && !listenerTask.isAlive() && releases.get() == 1;
        System.out.println("Discovery cancellation OK");
        if (args.length == 0) throw new AssertionError("test key required");
        char[] password = System.getenv("RELAY_TEST").toCharArray();
        KeyStore keys = KeyStore.getInstance(new File(args[0]), password);
        KeyManagerFactory km = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm());
        km.init(keys, password);
        SSLContext server = SSLContext.getInstance("TLS");
        server.init(km.getKeyManagers(), null, null);
        for (int mode = 0; mode < 5; mode++) {
            final int scenario = mode;
            try (ServerSocket listener = new ServerSocket(0, 1, InetAddress.getLoopbackAddress());
                 Socket pc = new Socket(listener.getInetAddress(), listener.getLocalPort());
                 Socket incoming = listener.accept();
                 InputStream anchor = mode == 1 ? new FileInputStream("../pc-cert.pem") :
                     new ByteArrayInputStream(keys.getCertificate("test").getEncoded())) {
                java.util.concurrent.FutureTask<Integer> result = new java.util.concurrent.FutureTask<>(() -> {
                    if (scenario == 2) return -1;
                    try (SSLSocket peer = (SSLSocket)server.getSocketFactory().createSocket(pc, "localhost", pc.getPort(), true)) {
                        peer.setUseClientMode(false);
                        if (scenario == 3) {
                            SSLParameters params = peer.getSSLParameters();
                            params.setApplicationProtocols(new String[]{"airrelay/2"});
                            peer.setSSLParameters(params);
                        }
                        peer.setSoTimeout(3000);
                        return peer.getInputStream().read();
                    } catch (IOException e) { return -1; }
                });
                new Thread(result).start();
                try (SSLSocket tls = mode < 3 ? Wire.authenticate(incoming, anchor, 1000) : Wire.authenticate(incoming, anchor, 1000, true)) {
                    assert mode == 0 || mode >= 3;
                    assert tls.getApplicationProtocol().equals(mode == 3 ? "airrelay/2" : "");
                    Wire.header(tls.getOutputStream(), Wire.code());
                } catch (SSLHandshakeException rejected) { assert mode == 1; }
                  catch (SocketTimeoutException timeout) { assert mode == 2; }
                assert result.get() == (mode == 0 || mode >= 3 ? 'W' : -1);
            }
        }
        System.out.println("TLS client, untrusted peer rejection and timeout OK");
    }
}
