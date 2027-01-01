package com.whackur.airrelay;

import java.io.*;
import java.net.*;
import java.security.*;
import java.security.cert.CertificateFactory;
import java.security.cert.X509Certificate;
import javax.net.ssl.*;

final class Wire {
    static final int RATE = 48000, SAMPLES = RATE / 50, FRAME_BYTES = SAMPLES * 2;

    static String code() {
        return String.format(java.util.Locale.ROOT, "%06d", new SecureRandom().nextInt(1000000));
    }

    static void header(OutputStream out, String code) throws IOException {
        out.write(("WM01" + code).getBytes(java.nio.charset.StandardCharsets.US_ASCII));
    }

    static final String V2 = "airrelay/2";

    static void headerV2(OutputStream out, String pin, byte[] identity) throws IOException {
        if (!pin.matches("[0-9]{6}") || identity.length != 32) throw new IllegalArgumentException();
        out.write(("WM02" + pin).getBytes(java.nio.charset.StandardCharsets.US_ASCII));
        out.write(identity);
    }

    static void frame(OutputStream out, short[] pcm, byte[] data) throws IOException {
        for (int i = 0; i < SAMPLES; i++) {
            data[2*i] = (byte) pcm[i];
            data[2*i+1] = (byte) (pcm[i] >>> 8);
        }
        out.write(data);
    }

    static final int PORT = 49382;
    static boolean privateIp(InetAddress ip) {
        return ip instanceof Inet4Address && ip.isSiteLocalAddress();
    }

    static SSLSocket authenticate(Socket raw, InputStream pem, int timeout) throws Exception {
        return authenticate(raw, pem, timeout, false);
    }

    /** Android callers set `offerV2` only on API 29 and later, which added ALPN. */
    static SSLSocket authenticate(Socket raw, InputStream pem, int timeout, boolean offerV2) throws Exception {
        X509Certificate pc = (X509Certificate) CertificateFactory.getInstance("X.509").generateCertificate(pem);
        pc.checkValidity();
        KeyStore onlyPc = KeyStore.getInstance(KeyStore.getDefaultType());
        onlyPc.load(null, null);
        onlyPc.setCertificateEntry("pc", pc);
        TrustManagerFactory tm = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm());
        tm.init(onlyPc);
        SSLContext context = SSLContext.getInstance("TLS");
        context.init(null, tm.getTrustManagers(), null);
        raw.setSoTimeout(timeout);
        SSLSocket tls = (SSLSocket) context.getSocketFactory().createSocket(raw,
                raw.getInetAddress().getHostAddress(), raw.getPort(), true);
        try {
            tls.setUseClientMode(true);
            tls.setSoTimeout(timeout);
            if (offerV2) {
                SSLParameters params = tls.getSSLParameters();
                //noinspection NewApi
                params.setApplicationProtocols(new String[]{V2});
                tls.setSSLParameters(params);
            }
            tls.startHandshake();
            if (!pc.equals(tls.getSession().getPeerCertificates()[0]))
                throw new SSLHandshakeException("Unexpected leaf");
            return tls;
        } catch (Exception failure) {
            raw.close();
            tls.close();
            throw failure;
        }
    }
}
