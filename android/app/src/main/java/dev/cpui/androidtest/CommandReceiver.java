package dev.cpui.androidtest;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/**
 * Explicit broadcasts from {@code adb shell am broadcast}. Not exported, so other apps cannot
 * drive the test runner.
 */
public final class CommandReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        String cmd = intent.getStringExtra("cmd");
        String arg = intent.getStringExtra("arg");
        if (cmd == null) {
            cmd = "";
        }
        if (arg == null) {
            arg = "";
        }
        android.util.Log.i("CPUI_TEST", "recv " + cmd + " " + arg);
        TestBridge.enqueue(cmd, arg);
    }
}
