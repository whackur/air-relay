package com.whackur.airrelay;

/** Extrema of one outgoing PCM frame, after gain and saturation. */
final class AudioLevel {
    static final int DEFAULT_PERCENT = 100, MAX_PERCENT = 200;
    int low, high;
    boolean clipped;

    int peak() { return Math.max(-low, high); }

    void apply(short[] pcm, int percent, boolean muted) {
        int gain = muted ? 0 : Math.min(MAX_PERCENT, Math.max(0, percent));
        low = Short.MAX_VALUE;
        high = Short.MIN_VALUE;
        clipped = false;
        for (int i = 0; i < pcm.length; i++) {
            int value = pcm[i] * gain / 100;
            if (value > Short.MAX_VALUE || value < Short.MIN_VALUE) clipped = true;
            int sample = Math.max(Short.MIN_VALUE, Math.min(Short.MAX_VALUE, value));
            pcm[i] = (short) sample;
            low = Math.min(low, sample);
            high = Math.max(high, sample);
        }
    }
}
