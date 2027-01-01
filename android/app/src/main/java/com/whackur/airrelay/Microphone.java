package com.whackur.airrelay;

import android.media.*;
import android.os.SystemClock;
import java.io.OutputStream;
import java.util.function.BooleanSupplier;

/** Records only while an authenticated PC stream is being written. */
final class Microphone {
    private static final int CHANNEL = AudioFormat.CHANNEL_IN_MONO, FORMAT = AudioFormat.ENCODING_PCM_16BIT;
    private static final int POLL_MS = 4;

    interface Gain { int percent(); boolean muted(); }
    interface Sent { void frame(AudioLevel level, long now); }

    private Microphone() {}

    static void stream(OutputStream out, Gain gain, BooleanSupplier stopped, Sent sent) throws Exception {
        int min = AudioRecord.getMinBufferSize(Wire.RATE, CHANNEL, FORMAT);
        if (min <= 0) throw new IllegalStateException();
        if (stopped.getAsBoolean()) return;
        // RelayService reports a revoked permission to the user when this throws.
        //noinspection MissingPermission
        AudioRecord mic = new AudioRecord(MediaRecorder.AudioSource.MIC, Wire.RATE, CHANNEL, FORMAT,
                Math.max(min, Wire.SAMPLES * 8));
        try {
            if (stopped.getAsBoolean()) return;
            mic.startRecording();
            if (mic.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING) throw new IllegalStateException();
            AudioLevel level = new AudioLevel();
            short[] pcm = new short[Wire.SAMPLES];
            byte[] bytes = new byte[Wire.FRAME_BYTES];
            int used = 0;
            while (!stopped.getAsBoolean()) {
                int n = mic.read(pcm, used, pcm.length - used, AudioRecord.READ_NON_BLOCKING);
                if (n < 0) throw new IllegalStateException();
                if (n == 0) { Thread.sleep(POLL_MS); continue; }
                used += n;
                if (used < pcm.length || stopped.getAsBoolean()) continue;
                level.apply(pcm, gain.percent(), gain.muted());
                if (stopped.getAsBoolean()) return;
                Wire.frame(out, pcm, bytes);
                sent.frame(level, SystemClock.elapsedRealtime());
                used = 0;
            }
        } finally {
            try { if (mic.getRecordingState() == AudioRecord.RECORDSTATE_RECORDING) mic.stop(); }
            finally { mic.release(); }
        }
    }
}
