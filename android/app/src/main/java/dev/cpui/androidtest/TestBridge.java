package dev.cpui.androidtest;

import android.app.Activity;
import android.content.Context;
import android.os.Debug;
import android.view.View;
import android.view.WindowInsets;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** JNI entry points and process facts the native runner reads as strings. */
public final class TestBridge {
    /** Registered from Rust. Queues a command and wakes the CPUI frame loop. */
    public static native void enqueue(String cmd, String arg);

    /** Connection created through {@code CpuiInputView.onCreateInputConnection}. */
    private static InputConnection connection;

    public static String sdk() {
        return Integer.toString(android.os.Build.VERSION.SDK_INT);
    }

    public static String counts() {
        return TestApp.creates + "," + TestApp.pauses + "," + TestApp.resumes;
    }

    public static String filesPath(Context context) {
        return context.getFilesDir().getAbsolutePath();
    }

    /** PSS in kB, native heap allocated bytes, native heap size bytes. */
    public static String memory() {
        Debug.MemoryInfo info = new Debug.MemoryInfo();
        Debug.getMemoryInfo(info);
        return info.getTotalPss()
            + ","
            + Debug.getNativeHeapAllocatedSize()
            + ","
            + Debug.getNativeHeapSize();
    }

    public static String night(Context context) {
        int mode = context.getResources().getConfiguration().uiMode;
        boolean night = (mode & android.content.res.Configuration.UI_MODE_NIGHT_MASK)
            == android.content.res.Configuration.UI_MODE_NIGHT_YES;
        return night ? "1" : "0";
    }

    public static String barAppearance(Activity activity) {
        if (android.os.Build.VERSION.SDK_INT < 30 || activity == null) {
            return "unsupported";
        }
        final String[] out = new String[] {"timeout"};
        CountDownLatch latch = new CountDownLatch(1);
        activity.runOnUiThread(() -> {
            try {
                android.view.WindowInsetsController ctrl = activity.getWindow().getInsetsController();
                out[0] = ctrl == null ? "null" : Integer.toString(ctrl.getSystemBarsAppearance());
            } catch (Exception error) {
                out[0] = "error:" + error.getClass().getSimpleName();
            }
            latch.countDown();
        });
        try {
            if (!latch.await(2, TimeUnit.SECONDS)) {
                return "timeout";
            }
        } catch (InterruptedException error) {
            return "interrupted";
        }
        return out[0];
    }

    /** System bars, cutout and IME insets in physical pixels: left,top,right,bottom. */
    public static String insets(Activity activity) {
        if (android.os.Build.VERSION.SDK_INT < 30) {
            return "";
        }
        View view = activity.getWindow().getDecorView();
        WindowInsets insets = view.getRootWindowInsets();
        if (insets == null) {
            return "";
        }
        int types = WindowInsets.Type.systemBars()
            | WindowInsets.Type.displayCutout()
            | WindowInsets.Type.ime();
        android.graphics.Insets edges = insets.getInsets(types);
        return edges.left + "," + edges.top + "," + edges.right + "," + edges.bottom;
    }

    /** Display refresh rate in Hz. */
    public static String refreshRate(Activity activity) {
        if (android.os.Build.VERSION.SDK_INT < 30) {
            return "60";
        }
        return Float.toString(activity.getDisplay().getRefreshRate());
    }

    /** {@code Configuration.fontScale}. */
    public static String fontScale(Context context) {
        return Float.toString(context.getResources().getConfiguration().fontScale);
    }

    /**
     * Drives {@code CpuiInputConnection} the way an input method does.
     * {@code op} is {@code open}, {@code reset}, {@code preedit:TEXT}, {@code commit:TEXT},
     * {@code backspace}, or {@code enter}.
     */
    public static String ime(Activity activity, String op) {
        if (activity == null || op == null) {
            return "missing";
        }
        final String[] out = new String[] {"timeout"};
        CountDownLatch latch = new CountDownLatch(1);
        activity.runOnUiThread(() -> {
            try {
                out[0] = imeOnUi(activity, op);
            } catch (Exception error) {
                connection = null;
                out[0] = "error " + error.getClass().getSimpleName() + " " + error.getMessage();
            }
            latch.countDown();
        });
        try {
            if (!latch.await(2, TimeUnit.SECONDS)) {
                return "timeout";
            }
        } catch (InterruptedException error) {
            return "interrupted";
        }
        return out[0] == null ? "missing" : out[0];
    }

    private static String imeOnUi(Activity activity, String op) throws Exception {
        if (op.equals("reset")) {
            connection = null;
            return "ok";
        }
        if (connection == null || op.equals("open")) {
            java.lang.reflect.Field field = activity.getClass().getDeclaredField("input");
            field.setAccessible(true);
            View input = (View) field.get(activity);
            if (input == null) {
                return "no-view";
            }
            EditorInfo info = new EditorInfo();
            connection = input.onCreateInputConnection(info);
            if (connection == null) {
                return "no-connection";
            }
            if (op.equals("open")) {
                return "ok";
            }
        }
        if (op.startsWith("preedit:")) {
            connection.setComposingText(op.substring("preedit:".length()), 1);
            return "ok";
        }
        if (op.startsWith("commit:")) {
            connection.commitText(op.substring("commit:".length()), 1);
            return "ok";
        }
        if (op.equals("backspace")) {
            connection.deleteSurroundingText(1, 0);
            return "ok";
        }
        if (op.equals("fwd_del")) {
            connection.deleteSurroundingText(0, 1);
            return "ok";
        }
        if (op.equals("key_del")) {
            connection.sendKeyEvent(new android.view.KeyEvent(android.view.KeyEvent.ACTION_DOWN, android.view.KeyEvent.KEYCODE_DEL));
            connection.sendKeyEvent(new android.view.KeyEvent(android.view.KeyEvent.ACTION_UP, android.view.KeyEvent.KEYCODE_DEL));
            return "ok";
        }
        if (op.equals("key_enter")) {
            connection.sendKeyEvent(new android.view.KeyEvent(android.view.KeyEvent.ACTION_DOWN, android.view.KeyEvent.KEYCODE_ENTER));
            connection.sendKeyEvent(new android.view.KeyEvent(android.view.KeyEvent.ACTION_UP, android.view.KeyEvent.KEYCODE_ENTER));
            return "ok";
        }
        if (op.equals("enter")) {
            connection.performEditorAction(EditorInfo.IME_ACTION_DONE);
            return "ok";
        }
        return "bad-op";
    }
}
