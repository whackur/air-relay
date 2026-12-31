package com.whackur.airrelay;

import java.util.Arrays;

/** Recent frame extrema for the waveform and the held peak shown as text. Main thread only. */
final class LevelHistory {
    private static final int METER_MS = 100, CLIP_NOTICE_MS = 1000;

    final int[] lows = new int[100], highs = new int[100];
    int next, displayedPeak;
    long frames, meterUpdates;
    private int peak;
    private long clipUntil, nextMeter;

    void add(int low, int high, boolean clipped, long now) {
        lows[next] = low;
        highs[next] = high;
        next = (next + 1) % lows.length;
        frames++;
        peak = Math.max(peak, Math.max(-low, high));
        if (clipped) clipUntil = now + CLIP_NOTICE_MS;
        if (now >= nextMeter) {
            displayedPeak = peak;
            peak = 0;
            nextMeter = now + METER_MS;
            meterUpdates++;
        }
    }

    boolean clipping(long now) { return now < clipUntil; }

    void clear() {
        Arrays.fill(lows, 0);
        Arrays.fill(highs, 0);
        next = peak = displayedPeak = 0;
        frames = meterUpdates = clipUntil = nextMeter = 0;
    }
}
