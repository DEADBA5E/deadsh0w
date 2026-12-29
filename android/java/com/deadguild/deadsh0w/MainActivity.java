package com.deadguild.deadsh0w;

import android.app.NativeActivity;
import android.app.Presentation;
import android.content.Context;
import android.hardware.display.DisplayManager;
import android.net.wifi.WifiManager;
import android.os.Bundle;
import android.provider.Settings;
import android.system.ErrnoException;
import android.system.Os;
import android.view.Display;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.WindowManager;

// The droid's own window is the tracker, drawn natively. The renderer's
// picture goes to the external display (HDMI, cast): a Presentation there
// hands its surface to the native side, and takes it back when the display
// goes.
public class MainActivity extends NativeActivity implements DisplayManager.DisplayListener {
    private WifiManager.MulticastLock multicast;
    private WifiManager.WifiLock wifi;
    private DisplayManager displays;
    private Output output;

    // The native activity loads this library itself, where JNI can't see it.
    static {
        System.loadLibrary("deadsh0w");
    }

    private native void output(Surface surface, int width, int height);

    private final class Output extends Presentation implements SurfaceHolder.Callback {
        Output(Context context, Display display) {
            super(context, display);
        }

        @Override
        protected void onCreate(Bundle state) {
            super.onCreate(state);
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            SurfaceView view = new SurfaceView(getContext());
            view.getHolder().addCallback(this);
            setContentView(view);
        }

        @Override
        public void surfaceCreated(SurfaceHolder holder) {
        }

        @Override
        public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
            output(holder.getSurface(), width, height);
        }

        @Override
        public void surfaceDestroyed(SurfaceHolder holder) {
            output(null, 0, 0);
        }
    }

    @Override
    protected void onCreate(Bundle state) {
        String name = Settings.Global.getString(getContentResolver(), Settings.Global.DEVICE_NAME);
        try {
            Os.setenv("TMPDIR", getCacheDir().getPath(), true);
            Os.setenv("DEADSH0W_NAME", name == null ? android.os.Build.MODEL : name, true);
        } catch (ErrnoException e) {
            throw new IllegalStateException(e);
        }
        WifiManager manager = getApplicationContext().getSystemService(WifiManager.class);
        multicast = manager.createMulticastLock("deadsh0w");
        multicast.acquire();
        wifi = manager.createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "deadsh0w");
        wifi.acquire();
        displays = getSystemService(DisplayManager.class);
        super.onCreate(state);
    }

    @Override
    protected void onStart() {
        super.onStart();
        displays.registerDisplayListener(this, null);
        present();
    }

    @Override
    protected void onStop() {
        displays.unregisterDisplayListener(this);
        dismiss();
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        wifi.release();
        multicast.release();
        super.onDestroy();
    }

    private void dismiss() {
        if (output != null) {
            output.dismiss();
            output = null;
        }
    }

    // Show the output on the first external display, or take it down when
    // there is none.
    private void present() {
        Display[] external = displays.getDisplays(DisplayManager.DISPLAY_CATEGORY_PRESENTATION);
        Display want = external.length > 0 ? external[0] : null;
        if (output != null && (want == null || output.getDisplay().getDisplayId() != want.getDisplayId())) {
            dismiss();
        }
        if (output == null && want != null) {
            output = new Output(this, want);
            try {
                output.show();
            } catch (WindowManager.InvalidDisplayException e) {
                output = null;
            }
        }
    }

    @Override
    public void onDisplayAdded(int id) {
        present();
    }

    @Override
    public void onDisplayRemoved(int id) {
        present();
    }

    @Override
    public void onDisplayChanged(int id) {
    }
}
