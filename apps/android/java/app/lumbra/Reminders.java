package app.lumbra;

import android.app.ActivityManager;
import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;

/** Gives a reminder of a guide programme when it is about to start, even if Lumbra is closed. */
public final class Reminders extends BroadcastReceiver {
    private static final int MAX = 40;
    private static final long LEEWAY = 4 * 60 * 1000L;

    /** One line per reminder: when, in milliseconds, title, detail and what OpenTitle receives. Replaces the previous ones. */
    static synchronized void set(Context c, String all) {
        File f = new File(c.getFilesDir(), "reminders.txt");
        // They are stored because switching the device off loses them.
        try { Files.write(f.toPath(), all.getBytes(StandardCharsets.UTF_8)); } catch (IOException e) { android.util.Log.w("lumbra", "reminders: " + e); }
        AlarmManager m = (AlarmManager) c.getSystemService(Context.ALARM_SERVICE);
        String[] v = all.isEmpty() ? new String[0] : all.split("\n");
        // Without permission for the exact time, Android may delay it: some leeway is asked for.
        boolean exact = Build.VERSION.SDK_INT < 31 || m.canScheduleExactAlarms();
        for (int i = 0; i < MAX; i++) {
            Intent n = new Intent(c, Reminders.class).setData(Uri.parse("lumbra-reminder:" + i));
            String[] p = i < v.length ? v[i].split("\t", 4) : new String[0];
            if (p.length < 4) {
                PendingIntent old = PendingIntent.getBroadcast(c, 0, n, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_NO_CREATE);
                if (old != null) { m.cancel(old); old.cancel(); }
                continue;
            }
            n.putExtra("title", p[1]).putExtra("text", p[2]).putExtra("line", p[3]).putExtra("at", Long.parseLong(p[0]));
            PendingIntent q = PendingIntent.getBroadcast(c, 0, n, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
            long at = Long.parseLong(p[0]);
            if (exact) m.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, q);
            else m.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at - LEEWAY, q);
        }
    }
    @Override public void onReceive(Context c, Intent i) {
        String title = i.getStringExtra("title");
        if (title == null) {
            // The device has been switched on: they have to be set again. Those already past are not announced late.
            try {
                StringBuilder left = new StringBuilder();
                for (String l : Files.readAllLines(new File(c.getFilesDir(), "reminders.txt").toPath(), StandardCharsets.UTF_8))
                    if (Long.parseLong(l.split("\t", 2)[0]) > System.currentTimeMillis()) left.append(left.length() > 0 ? "\n" : "").append(l);
                set(c, left.toString());
            } catch (IOException | NumberFormatException e) { /* There was none. */ }
            return;
        }
        // With the app in front, the app gives it; this one waits for its time in case it is closed before.
        ActivityManager.RunningAppProcessInfo me = new ActivityManager.RunningAppProcessInfo();
        ActivityManager.getMyMemoryState(me);
        long at = i.getLongExtra("at", 0);
        if (me.importance == ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND && System.currentTimeMillis() < at - 5000) {
            Intent n = new Intent(c, Reminders.class).setData(i.getData()).putExtras(i);
            ((AlarmManager) c.getSystemService(Context.ALARM_SERVICE)).setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, PendingIntent.getBroadcast(c, 0, n, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT));
            return;
        }
        NotificationManager m = (NotificationManager) c.getSystemService(Context.NOTIFICATION_SERVICE);
        m.createNotificationChannel(new NotificationChannel("programas", "Lumbra TV", NotificationManager.IMPORTANCE_HIGH));
        Intent intent = new Intent(c, OpenTitle.class).setData(i.getData()).putExtra("line", i.getStringExtra("line")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        m.notify(title.hashCode() | 1 << 28, new Notification.Builder(c, "programas").setSmallIcon(android.R.drawable.ic_media_play).setContentTitle(title).setContentText(i.getStringExtra("text"))
            .setContentIntent(PendingIntent.getActivity(c, 0, intent, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT)).setAutoCancel(true).build());
    }
}
