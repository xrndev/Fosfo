package app.lumbra;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.drawable.Icon;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.Bundle;

/** Controls outside Lumbra: headphones, floating window, notification and lock screen. Called from the main thread. */
final class MediaControls {
    private MediaControls() {}
    // The same as in `Mobile.command` in apps/android/src/lib.rs.
    private static final int RESUME = 1, PAUSE = 2, NEXT = 3, FORWARD = 4, BACK = 5, SEEK = 6;
    private static final String COMMAND = "app.lumbra.COMMAND";
    private static MediaSession session;
    private static AudioFocusRequest focus;
    private static boolean hasFocus;

    private static final BroadcastReceiver COMMANDS = new BroadcastReceiver() {
        // Unplugging the headphones pauses, so that it does not play through the speaker.
        @Override public void onReceive(Context c, Intent i) { Mobile.command(COMMAND.equals(i.getAction()) ? i.getIntExtra("what", PAUSE) : PAUSE, 0); }
    };

    private static void open(Activity a) {
        Context c = a.getApplicationContext();
        session = new MediaSession(c, "Lumbra");
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { Mobile.command(RESUME, 0); }
            @Override public void onPause() { Mobile.command(PAUSE, 0); }
            @Override public void onStop() { Mobile.command(PAUSE, 0); }
            @Override public void onSkipToNext() { Mobile.command(NEXT, 0); }
            @Override public void onSkipToPrevious() { Mobile.command(BACK, 0); }
            @Override public void onFastForward() { Mobile.command(FORWARD, 0); }
            @Override public void onRewind() { Mobile.command(BACK, 0); }
            @Override public void onCustomAction(String what, Bundle b) { Mobile.command("back".equals(what) ? BACK : FORWARD, 0); }
            @Override public void onSeekTo(long ms) { Mobile.command(SEEK, ms); }
        });
        session.setActive(true);
        IntentFilter f = new IntentFilter(COMMAND);
        f.addAction(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
        // 4: RECEIVER_NOT_EXPORTED.
        if (Build.VERSION.SDK_INT >= 33) c.registerReceiver(COMMANDS, f, 4); else c.registerReceiver(COMMANDS, f);
    }

    static void show(Activity a, String title, boolean paused, long ms, long total, float speed, boolean hasNext) {
        if (session == null) open(a);
        AudioManager audio = (AudioManager) a.getSystemService(Context.AUDIO_SERVICE);
        if (!paused && !hasFocus) {
            // A call or another app that starts playing pauses the video.
            focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN).setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MOVIE).build())
                .setOnAudioFocusChangeListener(k -> { if (k == AudioManager.AUDIOFOCUS_LOSS || k == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) { hasFocus = false; Mobile.command(PAUSE, 0); } }).build();
            hasFocus = audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
        }
        long actions = PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_FAST_FORWARD | PlaybackState.ACTION_REWIND | PlaybackState.ACTION_SEEK_TO;
        if (hasNext) actions |= PlaybackState.ACTION_SKIP_TO_NEXT;
        session.setPlaybackState(new PlaybackState.Builder().setActions(actions)
            // From Android 13 the system panel only shows these.
            .addCustomAction("back", "-10 s", android.R.drawable.ic_media_rew).addCustomAction("forward", "+10 s", android.R.drawable.ic_media_ff)
            .setState(paused ? PlaybackState.STATE_PAUSED : PlaybackState.STATE_PLAYING, ms, speed).build());
        session.setMetadata(new MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, title).putString(MediaMetadata.METADATA_KEY_ARTIST, "Lumbra").putLong(MediaMetadata.METADATA_KEY_DURATION, total).build());

        NotificationManager m = (NotificationManager) a.getSystemService(Context.NOTIFICATION_SERVICE);
        m.createNotificationChannel(new NotificationChannel("video", "Lumbra", NotificationManager.IMPORTANCE_LOW));
        Notification.Builder b = new Notification.Builder(a, "video").setSmallIcon(android.R.drawable.ic_media_play).setContentTitle(title).setOngoing(!paused).setShowWhen(false).setVisibility(Notification.VISIBILITY_PUBLIC)
            .setContentIntent(PendingIntent.getActivity(a, 0, a.getPackageManager().getLaunchIntentForPackage(a.getPackageName()), PendingIntent.FLAG_IMMUTABLE))
            .addAction(button(a, android.R.drawable.ic_media_rew, "-10 s", BACK))
            .addAction(button(a, paused ? android.R.drawable.ic_media_play : android.R.drawable.ic_media_pause, paused ? "▶" : "❚❚", paused ? RESUME : PAUSE))
            .addAction(button(a, android.R.drawable.ic_media_ff, "+10 s", FORWARD));
        if (hasNext) b.addAction(button(a, android.R.drawable.ic_media_next, "»", NEXT));
        m.notify(3, b.setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0, 1, 2)).build());
    }
    private static Notification.Action button(Context c, int icon, String text, int what) {
        PendingIntent p = PendingIntent.getBroadcast(c, what, new Intent(COMMAND).setPackage(c.getPackageName()).putExtra("what", what), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return new Notification.Action.Builder(Icon.createWithResource(c, icon), text, p).build();
    }
    static void hide(Activity a) {
        ((NotificationManager) a.getSystemService(Context.NOTIFICATION_SERVICE)).cancel(3);
        if (hasFocus) ((AudioManager) a.getSystemService(Context.AUDIO_SERVICE)).abandonAudioFocusRequest(focus);
        hasFocus = false;
        if (session == null) return;
        a.getApplicationContext().unregisterReceiver(COMMANDS);
        session.release();
        session = null;
    }
}
