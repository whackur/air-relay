package com.whackur.airrelay;

import java.io.*;
import java.net.*;
import java.util.concurrent.locks.LockSupport;
import javax.net.ssl.SSLSocket;

/** Local transport fixture: use the phone's actual TLS and PCM implementation. */
public final class Probe {
    public static void main(String[] args) throws Exception {
        try (ServerSocket server = new ServerSocket(Wire.PORT, 1, InetAddress.getByName("127.0.0.1"))) {
            server.setSoTimeout(12000);
            System.out.println("READY");
            try (Socket raw = server.accept(); InputStream cert = new FileInputStream("pc-cert.pem");
                 SSLSocket tls = Wire.authenticate(raw, cert, 4000)) {
                OutputStream out = tls.getOutputStream();
                Wire.header(out, System.getenv("AIR_TEST_CODE"));
                short[] pcm = new short[Wire.SAMPLES];
                byte[] data = new byte[2 * pcm.length];
                for (int i = 0; i < pcm.length; ++i)
                    pcm[i] = (short)(3000 * Math.sin(2 * Math.PI * 950 * i / Wire.RATE));
                long start = System.nanoTime();
                for (int i = 0; i < 115; ++i) {
                    try { Wire.frame(out, pcm, data); }
                    catch (IOException closed) { if (i < 88) throw closed; break; }
                    LockSupport.parkNanos(start + (i+1)*20_000_000L - System.nanoTime());
                }
            }
        }
    }
}
