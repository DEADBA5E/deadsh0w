package com.deadguild.deadsh0w;

import android.app.NativeActivity;
import android.net.wifi.WifiManager;
import android.os.Bundle;
import android.provider.Settings;
import android.system.ErrnoException;
import android.system.Os;

public class MainActivity extends NativeActivity {
    private WifiManager.MulticastLock multicast;

    @Override
    protected void onCreate(Bundle state) {
        String name = Settings.Global.getString(getContentResolver(), Settings.Global.DEVICE_NAME);
        try {
            Os.setenv("TMPDIR", getCacheDir().getPath(), true);
            Os.setenv("V1Z_NAME", name == null ? android.os.Build.MODEL : name, true);
        } catch (ErrnoException e) {
            throw new IllegalStateException(e);
        }
        multicast = getSystemService(WifiManager.class).createMulticastLock("deadsh0w");
        multicast.acquire();
        super.onCreate(state);
    }

    @Override
    protected void onDestroy() {
        multicast.release();
        super.onDestroy();
    }
}
