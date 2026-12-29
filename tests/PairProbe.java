package com.whackur.airrelay;

import java.io.*;
import java.net.*;
import java.security.SecureRandom;
import javax.net.ssl.SSLSocket;

public final class PairProbe {
    public static void main(String[] args) throws Exception {
        byte[] id = new byte[32];
        new SecureRandom().nextBytes(id);
        try (ServerSocket server = new ServerSocket(Wire.PORT, 1, InetAddress.getByName("127.0.0.1"))) {
            server.setSoTimeout(15000);
            System.out.println("READY");
            String first = System.getenv("AIR_TEST_CODE");
            for (int i = 0; i < 2; i++) {
                String pin = first;
                if (i > 0) while (pin.equals(first)) pin = Wire.code();
                try (Socket raw = server.accept(); InputStream cert = new FileInputStream("pc-cert.pem");
                     SSLSocket tls = Wire.authenticate(raw, cert, 5000, true)) {
                    if (!"airrelay/2".equals(tls.getApplicationProtocol())) throw new IOException("ALPN mismatch");
                    OutputStream out = tls.getOutputStream();
                    Wire.headerV2(out, pin, id);
                    short[] silence = new short[Wire.SAMPLES];
                    byte[] buffer = new byte[2 * silence.length];
                    Wire.frame(out, silence, buffer);
                    out.flush();
                    try {
                        while (tls.getInputStream().read() != -1) { }
                    } catch (SocketException reset) { /* Rust may close after one frame. */ }
                }
                System.out.println("session " + (i + 1) + " finished");
            }
        }
    }
}
