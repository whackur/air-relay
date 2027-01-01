package com.whackur.airrelay;

import android.content.Context;

/** Colors and sizes shared by the screen, the waveform and the settings dialog. */
final class Style {
    static final int INK = 0xff10283c, TEAL = 0xff00685e, GREY = 0xff495e70, PAGE = 0xfff3f7fa, ALERT = 0xffb3261e;

    private Style() {}

    static float dp(Context context, int n) { return n * context.getResources().getDisplayMetrics().density; }
}
