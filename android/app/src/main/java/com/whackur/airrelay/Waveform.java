package com.whackur.airrelay;

import android.content.Context;
import android.graphics.*;
import android.view.View;

final class Waveform extends View {
    private static final int BACKGROUND = 0xff10283c, AXIS = 0xff486377, SIGNAL = 0xff68e1cd;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private LevelHistory levels;

    Waveform(Context context) { super(context); }

    void show(LevelHistory levels) {
        this.levels = levels;
        invalidate();
    }

    private float dp(int n) { return n * getResources().getDisplayMetrics().density; }

    @Override protected void onDraw(Canvas canvas) {
        if (levels == null) return;
        int count = levels.lows.length;
        float mid = getHeight() / 2f, step = getWidth() / (float) count;
        paint.setColor(BACKGROUND);
        canvas.drawRoundRect(0, 0, getWidth(), getHeight(), dp(12), dp(12), paint);
        paint.setColor(AXIS);
        paint.setStrokeWidth(dp(1));
        canvas.drawLine(dp(4), mid, getWidth() - dp(4), mid, paint);
        paint.setColor(SIGNAL);
        paint.setStrokeWidth(step * .72f);
        for (int i = 0; i < count; i++) {
            int pos = (levels.next + i) % count;
            float x = (i + .5f) * step;
            canvas.drawLine(x, mid - mid * levels.highs[pos] / 32768f, x, mid - mid * levels.lows[pos] / 32768f, paint);
        }
    }
}
