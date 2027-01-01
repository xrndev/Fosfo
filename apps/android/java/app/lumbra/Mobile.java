package app.lumbra;

import android.app.Activity;
import android.app.PendingIntent;
import android.app.PictureInPictureParams;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageInstaller;
import android.media.AudioManager;
import android.media.audiofx.DynamicsProcessing;
import android.os.Build;
import android.provider.Settings;
import android.util.Rational;
import android.view.Display;
import android.view.WindowManager;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/** What Rust asks of Android. Except for the levels, it is called from the main thread. */
public final class Mobile {
    private Mobile() {}
    // It is already loaded, but this way Java finds its functions too.
    static { System.loadLibrary("lumbra"); }
    /** A command from outside the app; the numbers are those of MediaControls. */
    static native void command(int what, long value);

    /** orientation: SCREEN_ORIENTATION constant. video: hides the system bars. */
    public static void screen(Activity a, int orientation, boolean video) {
        a.setRequestedOrientation(orientation);
        // LAYOUT_STABLE | LAYOUT_HIDE_NAVIGATION | LAYOUT_FULLSCREEN, and for video HIDE_NAVIGATION | FULLSCREEN | IMMERSIVE_STICKY.
        a.getWindow().getDecorView().setSystemUiVisibility(0x700 | (video ? 0x1006 : 0));
        if (!video) {
            WindowManager.LayoutParams p = a.getWindow().getAttributes();
            p.screenBrightness = WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE;
            a.getWindow().setAttributes(p);
        }
    }

    public static void floating(Activity a, boolean auto, boolean now, int width, int height) {
        if (Build.VERSION.SDK_INT < 26 || !a.getPackageManager().hasSystemFeature("android.software.picture_in_picture")) return;
        PictureInPictureParams.Builder b = new PictureInPictureParams.Builder();
        // Android only accepts ratios between 1:2.39 and 2.39:1.
        double k = Math.max(0.42, Math.min(2.38, height > 0 ? (double) width / height : 16.0 / 9));
        b.setAspectRatio(new Rational((int) (k * 1000), 1000));
        // Appearing on its own when leaving exists since Android 12.
        if (Build.VERSION.SDK_INT >= 31) b.setAutoEnterEnabled(auto);
        try {
            if (now) a.enterPictureInPictureMode(b.build()); else a.setPictureInPictureParams(b.build());
        } catch (IllegalStateException e) {
            android.util.Log.w("lumbra", "floating window", e);
        }
    }

    public static float volume(Context c) {
        AudioManager m = (AudioManager) c.getSystemService(Context.AUDIO_SERVICE);
        return (float) m.getStreamVolume(AudioManager.STREAM_MUSIC) / m.getStreamMaxVolume(AudioManager.STREAM_MUSIC);
    }
    public static void setVolume(Context c, float v) {
        AudioManager m = (AudioManager) c.getSystemService(Context.AUDIO_SERVICE);
        int n = Math.round(v * m.getStreamMaxVolume(AudioManager.STREAM_MUSIC));
        if (n != m.getStreamVolume(AudioManager.STREAM_MUSIC)) m.setStreamVolume(AudioManager.STREAM_MUSIC, n, 0);
    }
    /** Number the player opens the sound with, so that effects can be applied to it. */
    public static int session(Context c) { return ((AudioManager) c.getSystemService(Context.AUDIO_SERVICE)).generateAudioSessionId(); }
    private static DynamicsProcessing night;
    /** Night mode: brings quiet and loud closer, raises voices and sets a ceiling. */
    public static void night(int session, boolean on) {
        if (Build.VERSION.SDK_INT < 28) return;
        if (night != null) { night.release(); night = null; }
        if (!on) return;
        try {
            DynamicsProcessing.Config k = new DynamicsProcessing.Config.Builder(DynamicsProcessing.VARIANT_FAVOR_FREQUENCY_RESOLUTION, 2, false, 0, true, 3, false, 0, true).build();
            DynamicsProcessing.Mbc m = new DynamicsProcessing.Mbc(true, true, 3);
            // Up to which frequency, attack, release, ratio, threshold, knee, gate, expansion, and gain before and after.
            m.setBand(0, new DynamicsProcessing.MbcBand(true, 200, 10, 300, 6, -34, 6, -90, 1, 0, 4));
            m.setBand(1, new DynamicsProcessing.MbcBand(true, 4500, 10, 300, 4, -34, 6, -90, 1, 0, 13));
            m.setBand(2, new DynamicsProcessing.MbcBand(true, 20000, 10, 300, 4, -34, 6, -90, 1, 0, 8));
            k.setMbcAllChannelsTo(m);
            k.setLimiterAllChannelsTo(new DynamicsProcessing.Limiter(true, true, 0, 1, 80, 10, -5, 0));
            night = new DynamicsProcessing(0, session, k);
            night.setEnabled(true);
        } catch (RuntimeException e) {
            android.util.Log.w("lumbra", "night mode", e);
        }
    }
    public static void widget(Activity a) { HomeWidget.refresh(a); WatchNext.refresh(a); }
    /** The one the user has given it or, failing that, the model. */
    public static String deviceName(Context c) {
        String s = Settings.Global.getString(c.getContentResolver(), "device_name");
        return s == null || s.trim().isEmpty() ? Build.MODEL : s;
    }
    public static void pickFile(Activity a) { a.startActivity(new Intent(a, PickFile.class)); }

    /** How far off each frame is; zero if they fit an exact number of times. */
    private static double drift(double hz, double fps) { double n = hz / fps; return n < 0.9 ? 1 : Math.abs(n - Math.round(n)) / Math.round(n); }
    /** Sets the screen to a refresh rate that suits the video, without changing resolution. Zero: the usual one. */
    public static void frameRate(Activity a, float fps) {
        Display d = a.getWindowManager().getDefaultDisplay();
        WindowManager.LayoutParams p = a.getWindow().getAttributes();
        int id = 0;
        if (fps >= 20 && fps <= 61) {
            Display.Mode current = d.getMode(), best = null;
            for (double limit : new double[] {0.0004, 0.0015}) {
                if (drift(current.getRefreshRate(), fps) < limit) { best = current; break; }
                for (Display.Mode m : d.getSupportedModes()) {
                    if (m.getPhysicalWidth() != current.getPhysicalWidth() || m.getPhysicalHeight() != current.getPhysicalHeight() || drift(m.getRefreshRate(), fps) >= limit) continue;
                    if (best == null || m.getRefreshRate() > best.getRefreshRate()) best = m;
                }
                if (best != null) break;
            }
            if (best == null || (best == current && p.preferredDisplayModeId == 0)) return;
            id = best.getModeId();
        }
        if (p.preferredDisplayModeId == id) return;
        p.preferredDisplayModeId = id;
        a.getWindow().setAttributes(p);
        android.util.Log.i("lumbra", "display mode " + id + " for " + fps);
    }
    public static float brightness(Activity a) {
        float b = a.getWindow().getAttributes().screenBrightness;
        return b >= 0 ? b : Settings.System.getInt(a.getContentResolver(), Settings.System.SCREEN_BRIGHTNESS, 128) / 255f;
    }
    public static void setBrightness(Activity a, float v) {
        WindowManager.LayoutParams p = a.getWindow().getAttributes();
        p.screenBrightness = Math.max(0.01f, v);
        a.getWindow().setAttributes(p);
    }

    /** Starts the queue; the first time it asks for permission for the notification. */
    public static void download(Activity a) {
        permission(a);
        try {
            a.startForegroundService(new Intent(a, Downloads.class));
        } catch (RuntimeException e) {
            // With the app in the background it is not always allowed: the queue goes on when it is opened again.
            android.util.Log.w("lumbra", "descargas", e);
        }
    }
    private static boolean asked;
    private static void permission(Activity a) {
        if (Build.VERSION.SDK_INT < 33 || asked) return;
        asked = true;
        if (a.checkSelfPermission("android.permission.POST_NOTIFICATIONS") != 0) a.requestPermissions(new String[] {"android.permission.POST_NOTIFICATIONS"}, 1);
    }
    /** Notices of new episodes with the app closed. ask: the user has just asked for them. */
    public static void notices(Activity a, boolean on, boolean ask) {
        if (on && ask) permission(a);
        Notices.schedule(a, on);
    }

    /** Reminders of guide programmes. Empty removes them. */
    public static void reminders(Activity a, String all) {
        if (!all.isEmpty()) permission(a);
        Reminders.set(a, all);
    }
    /** The app is being looked at, and not in a floating window. */
    public static boolean watched(Activity a) { return a.hasWindowFocus() && !a.isInPictureInPictureMode(); }
    /** Opens the camera to read another device's code. */
    public static void scan(Activity a, String text) { a.startActivity(new Intent(a, Scanner.class).putExtra("text", text)); }
    public static boolean canListen(Context c) { return VoiceInput.available(c); }
    /** Listens to a search. language: such as es-ES. */
    public static void listen(Activity a, String language) { a.startActivity(new Intent(a, VoiceInput.class).putExtra("text", language)); }
    public static void share(Activity a, String text) {
        a.startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null));
    }

    /** null title: nothing is playing any more. */
    public static void playing(Activity a, String title, boolean paused, long ms, long total, float speed, boolean hasNext) {
        if (title == null) MediaControls.hide(a); else MediaControls.show(a, title, paused, ms, total, speed, hasNext);
    }

    /** Installs a downloaded version, with Android's permission and confirmation, which checks that the signature is the same. */
    public static void install(Activity a, String apk) {
        final Context c = a.getApplicationContext();
        final String action = "app.lumbra.INSTALL";
        BroadcastReceiver r = new BroadcastReceiver() {
            @Override public void onReceive(Context x, Intent i) {
                int status = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
                if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) { a.startActivity(((Intent) i.getParcelableExtra(Intent.EXTRA_INTENT))); return; }
                c.unregisterReceiver(this);
                if (status != PackageInstaller.STATUS_SUCCESS) android.util.Log.w("lumbra", "install: " + i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE));
            }
        };
        if (Build.VERSION.SDK_INT >= 33) c.registerReceiver(r, new IntentFilter(action), 4); else c.registerReceiver(r, new IntentFilter(action));
        new Thread(() -> {
            PackageInstaller p = c.getPackageManager().getPackageInstaller();
            try {
                PackageInstaller.SessionParams k = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
                k.setAppPackageName(c.getPackageName());
                try (PackageInstaller.Session s = p.openSession(p.createSession(k))) {
                    File f = new File(apk);
                    try (InputStream in = new FileInputStream(f); OutputStream out = s.openWrite("lumbra", 0, f.length())) {
                        byte[] b = new byte[1 << 16];
                        for (int n; (n = in.read(b)) > 0; ) out.write(b, 0, n);
                        s.fsync(out);
                    }
                    // Android fills in the result, so it has to be mutable.
                    int mode = Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0;
                    s.commit(PendingIntent.getBroadcast(c, 0, new Intent(action).setPackage(c.getPackageName()), mode | PendingIntent.FLAG_UPDATE_CURRENT).getIntentSender());
                }
            } catch (IOException | RuntimeException e) {
                android.util.Log.w("lumbra", "install", e);
            }
        }, "install").start();
    }
}
