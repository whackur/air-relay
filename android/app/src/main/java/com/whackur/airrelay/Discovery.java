package com.whackur.airrelay;

import java.net.*;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;

final class Discovery extends Thread implements java.io.Closeable {
    static final int PORT = 49383;
    private static final String QUERY = "AIRRELAY/1 DISCOVER ";
    private static final int LENGTH = QUERY.length() + 16;
    private static final String ANSWER = "AIRRELAY/1 READY ";
    private static final int OPEN_ATTEMPTS = 3, RETRY_MS = 250;

    private final DatagramSocket socket;
    private final InetAddress ip;
    private final int prefix;
    private final boolean checkRoute;
    private final Runnable release, failed;
    private volatile boolean closed;

    Discovery(DatagramSocket socket, InetAddress ip, int prefix, boolean checkRoute, Runnable release, Runnable failed) {
        this.socket = socket;
        this.ip = ip;
        this.prefix = prefix;
        this.checkRoute = checkRoute;
        this.release = release;
        this.failed = failed;
    }

    @Override public synchronized void close() {
        if (closed) return;
        closed = true;
        socket.close();
        release.run();
    }

    @Override public void run() {
        // The extra byte distinguishes oversize datagrams from an exact-length request.
        byte[] buffer = new byte[LENGTH + 1];
        DatagramPacket packet = new DatagramPacket(buffer, buffer.length);
        try {
            while (!closed) {
                packet.setLength(buffer.length);
                socket.receive(packet);
                DatagramPacket answer = reply(ip, prefix, packet);
                if (answer == null) continue;
                if (checkRoute && !routesVia(ip, answer.getAddress(), answer.getPort())) continue;
                if (!closed) socket.send(answer);
            }
        } catch (java.io.IOException | RuntimeException e) {
            if (!closed) failed.run();
        } finally { close(); }
    }

    static boolean routesVia(InetAddress local, InetAddress peer, int port) {
        // A UDP connect selects a source address without sending a discovery packet.
        try (DatagramSocket route = new DatagramSocket()) {
            route.connect(new InetSocketAddress(peer, port));
            return local.equals(route.getLocalAddress());
        } catch (java.io.IOException | SecurityException unavailable) {
            return false;
        }
    }

    interface Binder { void bind(DatagramSocket socket) throws java.io.IOException; }

    static DatagramSocket open(int port, Binder network, java.util.function.BooleanSupplier useSystemRoute)
            throws java.io.IOException {
        for (int attempt = 1; ; attempt++) {
            String stage = "search setup";
            try {
                // Bind directly without requiring SO_REUSEADDR or sharing the discovery port.
                DatagramSocket socket = new DatagramSocket(port);
                try {
                    stage = "Wi-Fi binding";
                    if (!useSystemRoute.getAsBoolean()) network.bind(socket);
                    return socket;
                } catch (java.io.IOException | RuntimeException e) {
                    socket.close();
                    throw e;
                }
            } catch (SocketException e) {
                if (attempt == OPEN_ATTEMPTS) {
                    SocketException failure = new SocketException(stage + " · " +
                            (e.getMessage() == null ? e.getClass().getSimpleName() : e.getMessage()));
                    failure.initCause(e);
                    throw failure;
                }
                try { Thread.sleep(RETRY_MS); }
                catch (InterruptedException interrupted) {
                    Thread.currentThread().interrupt();
                    throw new java.io.InterruptedIOException();
                }
            }
        }
    }

    static boolean allowed(InetAddress local, int prefix, InetAddress peer) {
        if (!Wire.privateIp(local) || !Wire.privateIp(peer) || local.equals(peer)
                || prefix < 1 || prefix > 31) return false;
        int here = ByteBuffer.wrap(local.getAddress()).getInt();
        int there = ByteBuffer.wrap(peer.getAddress()).getInt();
        int hosts = -1 >>> prefix;
        if (((here ^ there) & ~hosts) != 0) return false;
        return prefix == 31 || ((there & hosts) != 0 && (there & hosts) != hosts);
    }

    static DatagramPacket reply(InetAddress local, int prefix, DatagramPacket packet) {
        if (packet.getLength() != LENGTH || packet.getPort() <= 0
                || !allowed(local, prefix, packet.getAddress())) return null;
        String text = new String(packet.getData(), packet.getOffset(), LENGTH, StandardCharsets.US_ASCII);
        if (!text.startsWith(QUERY)) return null;
        String nonce = text.substring(QUERY.length());
        if (!nonce.matches("[0-9a-f]{16}")) return null;
        byte[] data = (ANSWER + nonce).getBytes(StandardCharsets.US_ASCII);
        return new DatagramPacket(data, data.length, packet.getAddress(), packet.getPort());
    }
}
