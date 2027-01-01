package app.lumbra;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;

/** Runs the download queue in its own process: it goes on even if Lumbra is closed. Rust does the work. */
public final class Downloads extends Service {
    static { System.loadLibrary("lumbra"); }
    private static Downloads running;
    private final Handler main = new Handler(Looper.getMainLooper());
    private PowerManager.WakeLock wakeLock;
    private ConnectivityManager.NetworkCallback network;
    private boolean working;
    private int lastId;

    /** Downloads until the queue is empty. dir: data folder. */
    private static native void work(String dir);
    private static native void wifi(boolean on);

    /** From Rust. part: percentage, -1 if unknown, 100 when finished and -2 if it has failed. */
    static void notice(String title, String detail, int part) {
        Downloads d = running;
        if (d == null) return;
        NotificationManager m = d.manager();
        if (part == 100 || part == -2) m.notify(title.hashCode() | 1 << 30, d.notification(title, detail, part)); else m.notify(1, d.notification(title, detail, part));
    }
    private NotificationManager manager() { return (NotificationManager) getSystemService(NOTIFICATION_SERVICE); }
    private Notification notification(String title, String detail, int part) {
        PendingIntent open = PendingIntent.getActivity(this, 0, getPackageManager().getLaunchIntentForPackage(getPackageName()), PendingIntent.FLAG_IMMUTABLE);
        boolean done = part == 100 || part == -2;
        Notification.Builder b = new Notification.Builder(this, "descargas").setContentTitle(title).setContentText(detail).setContentIntent(open).setOnlyAlertOnce(true)
            .setSmallIcon(part == 100 ? android.R.drawable.stat_sys_download_done : part == -2 ? android.R.drawable.stat_notify_error : android.R.drawable.stat_sys_download);
        if (done) b.setAutoCancel(true); else b.setOngoing(true).setProgress(100, Math.max(0, part), part < 0);
        return b.build();
    }

    @Override public int onStartCommand(Intent i, int flags, int id) {
        running = this;
        lastId = id;
        manager().createNotificationChannel(new NotificationChannel("descargas", "Lumbra", NotificationManager.IMPORTANCE_LOW));
        try {
            // 1: FOREGROUND_SERVICE_TYPE_DATA_SYNC.
            if (Build.VERSION.SDK_INT >= 29) startForeground(1, notification("Lumbra", "", -1), 1); else startForeground(1, notification("Lumbra", "", -1));
        } catch (RuntimeException e) {
            // If Android reopens it on its own it may not be allowed: the queue goes on when Lumbra is opened.
            android.util.Log.w("lumbra", "download service", e);
            stopSelf();
            return START_NOT_STICKY;
        }
        if (wakeLock == null) {
            wakeLock = ((PowerManager) getSystemService(POWER_SERVICE)).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "lumbra:download");
            wakeLock.acquire(6 * 3600 * 1000L);
            watchNetwork();
        }
        begin();
        return START_STICKY;
    }
    private void begin() {
        if (working) return;
        working = true;
        final int id = lastId;
        new Thread(() -> {
            work(getFilesDir().getAbsolutePath());
            main.post(() -> { working = false; if (id != lastId) begin(); else stopSelf(); });
        }, "descargas").start();
    }
    /** Whether the network is metered. */
    private void watchNetwork() {
        ConnectivityManager c = (ConnectivityManager) getSystemService(CONNECTIVITY_SERVICE);
        wifi(!c.isActiveNetworkMetered());
        network = new ConnectivityManager.NetworkCallback() {
            @Override public void onCapabilitiesChanged(Network n, NetworkCapabilities k) { wifi(k.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)); }
            @Override public void onLost(Network n) { wifi(false); }
        };
        c.registerDefaultNetworkCallback(network);
    }
    @Override public void onDestroy() {
        running = null;
        if (network != null) ((ConnectivityManager) getSystemService(CONNECTIVITY_SERVICE)).unregisterNetworkCallback(network);
        if (wakeLock != null && wakeLock.isHeld()) wakeLock.release();
        super.onDestroy();
        // The Rust thread must not go on without the service. This process does nothing else.
        System.exit(0);
    }
    /** Android 15 allows six hours a day at most: after that it has to stop. */
    @Override public void onTimeout(int id, int kind) { stopSelf(); }
    @Override public IBinder onBind(Intent i) { return null; }
}
