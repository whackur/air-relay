package com.whackur.airrelay;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.widget.*;

/** Display preferences and the dialog that changes them. */
final class Settings {
    private static final String ROTATION = "rotation";

    private enum Rotation {
        AUTO(R.string.rotation_auto, ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED),
        PORTRAIT(R.string.rotation_portrait, ActivityInfo.SCREEN_ORIENTATION_PORTRAIT),
        LANDSCAPE(R.string.rotation_landscape, ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE);

        final int label;
        final int orientation;

        Rotation(int label, int orientation) {
            this.label = label;
            this.orientation = orientation;
        }
    }

    private Settings() {}

    private static SharedPreferences prefs(Context context) {
        return context.getSharedPreferences("settings", Context.MODE_PRIVATE);
    }

    private static Rotation rotation(Context context) {
        String saved = prefs(context).getString(ROTATION, null);
        for (Rotation value : Rotation.values()) if (value.name().equals(saved)) return value;
        return Rotation.AUTO;
    }

    static void apply(Activity activity) { activity.setRequestedOrientation(rotation(activity).orientation); }

    static void show(Activity activity) {
        int pad = Math.round(24 * activity.getResources().getDisplayMetrics().density);
        LinearLayout column = new LinearLayout(activity);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setPadding(pad, pad / 2, pad, 0);
        column.addView(label(activity, activity.getString(R.string.rotation)));
        RadioGroup group = new RadioGroup(activity);
        Rotation selected = rotation(activity);
        for (Rotation value : Rotation.values()) {
            RadioButton choice = new RadioButton(activity);
            choice.setId(value.ordinal() + 1);
            choice.setText(value.label);
            choice.setTextSize(16);
            choice.setMinHeight(pad * 2);
            choice.setChecked(value == selected);
            group.addView(choice, -1, -2);
        }
        group.setOnCheckedChangeListener((view, id) -> {
            if (id < 1) return;
            prefs(activity).edit().putString(ROTATION, Rotation.values()[id - 1].name()).apply();
            apply(activity);
        });
        column.addView(group);
        column.addView(label(activity, activity.getString(R.string.version, version(activity))));
        ScrollView scroll = new ScrollView(activity);
        scroll.addView(column);
        new AlertDialog.Builder(activity).setTitle(R.string.settings).setView(scroll).setPositiveButton(R.string.close, null).show();
    }

    private static TextView label(Context context, String text) {
        TextView view = new TextView(context);
        view.setText(text);
        view.setTextSize(15);
        view.setTextColor(0xff495e70);
        return view;
    }

    private static String version(Context context) {
        try { return context.getPackageManager().getPackageInfo(context.getPackageName(), 0).versionName; }
        catch (PackageManager.NameNotFoundException impossible) { return "—"; }
    }
}
