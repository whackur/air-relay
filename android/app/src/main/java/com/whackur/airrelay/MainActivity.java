package com.whackur.airrelay;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.content.*;
import android.graphics.*;
import java.util.Locale;
import android.os.*;
import android.view.*;
import android.widget.*;

public final class MainActivity extends Activity {
    private final Handler ui = new Handler(Looper.getMainLooper());
    private LinearLayout column;
    private TextView address, code, codeTitle, status;
    private Button button, mute;
    private TextView timer, meter, volume, hint;
    private Waveform waveform;
    private SeekBar slider;
    private RelayService relay;
    private boolean resumed, pending, bound;
    private long lastFrame = -1, lastSecond = -1, lastMeter;
    private TextView line(String text, int size, int color) {
        TextView view = new TextView(this);
        view.setText(text);
        view.setTextSize(size);
        view.setTextColor(color);
        view.setGravity(Gravity.CENTER);
        view.setPadding(0, dp(4), 0, dp(4));
        column.addView(view, -1, -2);
        return view;
    }

    private int dp(int n) { return Math.round(Style.dp(this, n)); }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        Settings.apply(this);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setGravity(Gravity.CENTER);
        column.setBackgroundColor(Style.PAGE);
        column.setPadding(dp(24), dp(56), dp(24), dp(56));
        // In landscape the camera cutout and navigation bar sit at the sides.
        if (Build.VERSION.SDK_INT >= 30) scroll.setOnApplyWindowInsetsListener((view, insets) -> {
            Insets safe = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            column.setPadding(dp(24) + safe.left, dp(16) + safe.top, dp(24) + safe.right, dp(16) + safe.bottom);
            return insets;
        });
        scroll.addView(column);
        setContentView(scroll);
        FrameLayout header = new FrameLayout(this);
        TextView title = line("Air Relay", 28, Style.INK);
        column.removeView(title);
        header.addView(title, new FrameLayout.LayoutParams(-1, -2, Gravity.CENTER));
        ImageButton settings = new ImageButton(this, null, android.R.attr.borderlessButtonStyle);
        settings.setImageResource(R.drawable.ic_settings);
        settings.setContentDescription(getString(R.string.settings));
        settings.setOnClickListener(v -> Settings.show(this));
        header.addView(settings, new FrameLayout.LayoutParams(dp(48), dp(48), Gravity.CENTER_VERTICAL | Gravity.END));
        column.addView(header, -1, -2);
        status = line(getString(R.string.idle), 16, Style.TEAL);
        status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        timer = line("", 15, Style.GREY);
        codeTitle = line(getString(R.string.code_title), 15, Style.GREY);
        code = line("—", 30, Style.TEAL);
        code.setLetterSpacing(0.12f);
        hint = line("", 14, Style.GREY);
        address = line("", 14, Style.GREY);
        button = new Button(this);
        button.setText(getString(R.string.start));
        button.setTextSize(19);
        button.setTextColor(Color.WHITE);
        button.setBackgroundTintList(android.content.res.ColorStateList.valueOf(Style.TEAL));
        column.addView(button, -1, dp(58));
        line(getString(R.string.wave), 15, Style.GREY);
        waveform = new Waveform(this);
        column.addView(waveform, -1, dp(94));
        meter = line(getString(R.string.peak_idle), 15, Style.GREY);
        volume = line("", 17, Style.INK);
        slider = new SeekBar(this);
        slider.setContentDescription(getString(R.string.volume_description));
        slider.setMax(AudioLevel.MAX_PERCENT);
        slider.setProgress(AudioLevel.DEFAULT_PERCENT);
        slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            public void onProgressChanged(SeekBar view, int value, boolean user) {
                if (user && relay != null) controls(value, relay.muted);
            }
            public void onStartTrackingTouch(SeekBar view) {}
            public void onStopTrackingTouch(SeekBar view) {}
        });
        column.addView(slider, -1, dp(48));
        LinearLayout row = new LinearLayout(this);
        mute = new Button(this);
        mute.setText(getString(R.string.mute));
        mute.setOnClickListener(v -> {
            if (relay != null) controls(relay.gain, !relay.muted);
        });
        Button reset = new Button(this);
        reset.setText(getString(R.string.volume_reset));
        reset.setOnClickListener(v -> { if (relay != null) controls(AudioLevel.DEFAULT_PERCENT, relay.muted); });
        row.addView(mute, new LinearLayout.LayoutParams(0, -2, 1));
        row.addView(reset, new LinearLayout.LayoutParams(0, -2, 1));
        column.addView(row, -1, -2);
        line(getString(R.string.background_note), 14, Style.GREY);
        button.setEnabled(false);
        button.setOnClickListener(v -> {
            if (!resumed || relay == null) return;
            if (relay.active()) relay.stopSession(getString(R.string.stopped));
            else if (allowed()) relay.begin();
            else {
                java.util.ArrayList<String> missing = new java.util.ArrayList<>();
                if (!granted(Manifest.permission.RECORD_AUDIO)) missing.add(Manifest.permission.RECORD_AUDIO);
                if (Build.VERSION.SDK_INT >= 33 && !granted(Manifest.permission.POST_NOTIFICATIONS))
                    missing.add(Manifest.permission.POST_NOTIFICATIONS);
                requestPermissions(missing.toArray(new String[0]), 1);
            }
            render();
        });
    }

    private boolean granted(String name) { return checkSelfPermission(name) == PackageManager.PERMISSION_GRANTED; }
    private boolean allowed() {
        return granted(Manifest.permission.RECORD_AUDIO) &&
                (Build.VERSION.SDK_INT < 33 || granted(Manifest.permission.POST_NOTIFICATIONS));
    }
    @Override public void onRequestPermissionsResult(int id, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(id, permissions, results);
        if (id != 1) return;
        pending = results.length > 0 && allowed();
        if (!pending && relay != null && !relay.active()) relay.status = getString(R.string.allow_permissions);
        resumeStart();
    }
    private void resumeStart() {
        if (pending && resumed && relay != null) {
            pending = false;
            if (allowed()) relay.begin();
        }
    }
    private final ServiceConnection connection = new ServiceConnection() {
        public void onServiceConnected(ComponentName name, IBinder binder) {
            relay = ((RelayService.Local) binder).service();
            button.setEnabled(true);
            lastFrame = lastSecond = -1;
            lastMeter = 0;
            updateVolume();
            resumeStart();
            render();
        }
        public void onServiceDisconnected(ComponentName name) {
            relay = null;
            button.setEnabled(false);
            code.setText("—");
            status.setText(getString(R.string.service_ended));
        }
    };
    @Override protected void onStart() {
        super.onStart();
        bound = bindService(new Intent(this, RelayService.class), connection, BIND_AUTO_CREATE);
    }
    @Override protected void onResume() {
        super.onResume();
        resumed = true;
        resumeStart();
        refresh.run();
    }
    @Override protected void onPause() {
        resumed = false;
        ui.removeCallbacks(refresh);
        super.onPause();
    }
    @Override protected void onStop() {
        if (bound) unbindService(connection);
        bound = false;
        relay = null;
        button.setEnabled(false);
        super.onStop();
    }
    private void controls(int gain, boolean muted) {
        relay.controls(gain, muted);
        updateVolume();
        render();
    }
    private void updateVolume() {
        int gain = relay.gain;
        boolean muted = relay.muted;
        slider.setProgress(gain);
        volume.setText(getString(muted ? R.string.volume_muted : R.string.volume, gain));
        mute.setText(muted ? R.string.unmute : R.string.mute);
    }
    private final Runnable refresh = new Runnable() {
        public void run() {
            render();
            ui.postDelayed(this, relay != null && relay.started() != 0 ? 40 : 250);
        }
    };
    private static void text(TextView view, String value) {
        if (!value.contentEquals(view.getText())) view.setText(value);
    }
    private void render() {
        if (relay == null) return;
        LevelHistory levels = relay.levels;
        text(status, relay.status);
        text(hint, relay.hint);
        text(code, relay.code());
        // The code only matters while a PC may ask for it.
        int waiting = relay.active() && relay.started() == 0 ? View.VISIBLE : View.GONE;
        codeTitle.setVisibility(waiting);
        code.setVisibility(waiting);
        text(address, relay.address);
        text(button, getString(relay.active() ? R.string.stop : R.string.start));
        long now = SystemClock.elapsedRealtime(), start = relay.started();
        long seconds = start == 0 ? 0 : Math.max(0, now - start) / 1000;
        if (lastSecond != seconds) {
            lastSecond = seconds;
            timer.setText(String.format(Locale.ROOT, getString(R.string.timer), seconds / 3600, seconds / 60 % 60, seconds % 60));
        }
        if (lastFrame == levels.frames) return;
        lastFrame = levels.frames;
        waveform.show(levels);
        if (start == 0) {
            meter.setTextColor(Style.GREY);
            meter.setText(getString(R.string.peak_idle));
        } else if (lastMeter != levels.meterUpdates) {
            lastMeter = levels.meterUpdates;
            int peak = levels.displayedPeak;
            boolean clip = levels.clipping(now);
            String db = peak == 0 ? "−∞" : String.format(Locale.ROOT, "%.1f", 20 * Math.log10(peak / 32768.0));
            meter.setText(getString(clip ? R.string.peak_clipping : R.string.peak, db));
            meter.setTextColor(clip ? Style.ALERT : Style.TEAL);
        }
    }
}
