package com.whackur.airrelay;

import java.net.*;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;

final class Discovery extends Thread implements java.io.Closeable {
    private final DatagramSocket socket;
    private final InetAddress ip;
    private final int prefix;
    private final Runnable release, failed;
    private volatile boolean closed;

    Discovery(DatagramSocket socket, InetAddress ip, int prefix, Runnable release, Runnable failed) {
        this.socket = socket;
        this.ip = ip;
        this.prefix = prefix;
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
                if (answer != null && !closed) socket.send(answer);
            }
        } catch (java.io.IOException | RuntimeException e) {
            if (!closed) failed.run();
        } finally { close(); }
    }

    interface Binder { void bind(DatagramSocket socket) throws java.io.IOException; }

    static DatagramSocket open(int port, Binder network, java.util.function.BooleanSupplier defaultWifi)
            throws java.io.IOException {
        DatagramSocket socket = new DatagramSocket(null);
        try {
            // Reserve the listening port before Android touches the socket descriptor.
            socket.setReuseAddress(true);
            socket.bind(new InetSocketAddress("0.0.0.0", port));
            if (!defaultWifi.getAsBoolean()) network.bind(socket);
            return socket;
        } catch (java.io.IOException | RuntimeException e) {
            socket.close();
            throw e;
        }
    }

    static final int PORT = 49383;
    private static final String QUERY = "AIRRELAY/1 DISCOVER ";
    private static final int LENGTH = QUERY.length() + 16;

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
        byte[] data = ("AIRRELAY/1 READY " + nonce).getBytes(StandardCharsets.US_ASCII);
        return new DatagramPacket(data, data.length, packet.getAddress(), packet.getPort());
    }
}
