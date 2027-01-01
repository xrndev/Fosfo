package app.lumbra;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;

/** Every few hours, with Lumbra closed, checks for new episodes of the series being followed. */
public final class Notices extends JobService {
    static { System.loadLibrary("lumbra"); }
    /** Title and detail of each new episode, one after another. */
    private static native String[] newEpisodes(String dir);

    static void schedule(Context c, boolean on) {
        JobScheduler j = (JobScheduler) c.getSystemService(JOB_SCHEDULER_SERVICE);
        if (!on) { j.cancel(1); return; }
        if (j.getPendingJob(1) == null)
            j.schedule(new JobInfo.Builder(1, new ComponentName(c, Notices.class)).setPeriodic(6 * 3600 * 1000L).setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).setPersisted(true).build());
    }
    @Override public boolean onStartJob(JobParameters p) {
        new Thread(() -> {
            String[] v = newEpisodes(getFilesDir().getAbsolutePath());
            NotificationManager m = (NotificationManager) getSystemService(NOTIFICATION_SERVICE);
            m.createNotificationChannel(new NotificationChannel("episodios", "Lumbra", NotificationManager.IMPORTANCE_DEFAULT));
            PendingIntent open = PendingIntent.getActivity(this, 0, getPackageManager().getLaunchIntentForPackage(getPackageName()), PendingIntent.FLAG_IMMUTABLE);
            for (int i = 0; v != null && i + 1 < v.length; i += 2)
                m.notify(v[i].hashCode() | 1 << 29, new Notification.Builder(this, "episodios").setSmallIcon(android.R.drawable.ic_media_play).setContentTitle(v[i]).setContentText(v[i + 1]).setContentIntent(open).setAutoCancel(true).build());
            jobFinished(p, false);
        }, "notices").start();
        return true;
    }
    @Override public boolean onStopJob(JobParameters p) { return true; }
}
