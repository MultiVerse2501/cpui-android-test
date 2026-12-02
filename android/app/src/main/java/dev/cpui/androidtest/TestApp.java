package dev.cpui.androidtest;

import android.app.Activity;
import android.app.Application;
import android.os.Bundle;

/** Counts activity lifecycle events so tests can see rotation and backgrounding. */
public final class TestApp extends Application {
    public static volatile int creates;
    public static volatile int pauses;
    public static volatile int resumes;

    @Override
    public void onCreate() {
        super.onCreate();
        registerActivityLifecycleCallbacks(new ActivityLifecycleCallbacks() {
            @Override
            public void onActivityCreated(Activity activity, Bundle state) {
                creates++;
            }

            @Override
            public void onActivityStarted(Activity activity) {}

            @Override
            public void onActivityResumed(Activity activity) {
                resumes++;
            }

            @Override
            public void onActivityPaused(Activity activity) {
                pauses++;
            }

            @Override
            public void onActivityStopped(Activity activity) {}

            @Override
            public void onActivitySaveInstanceState(Activity activity, Bundle state) {}

            @Override
            public void onActivityDestroyed(Activity activity) {}
        });
    }
}
