package app.lumbra;

import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.media.tv.TvContract;
import android.media.tv.TvContract.WatchNextPrograms;
import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** "Continue watching" on the Android TV and Google TV home screen, with the same as the widget. Fire TV does not offer it. */
final class WatchNext {
    private WatchNext() {}
    static void refresh(Context a) {
        Context c = a.getApplicationContext();
        if (!c.getPackageManager().hasSystemFeature("android.software.leanback")) return;
        new Thread(() -> {
            try { publish(c); } catch (RuntimeException e) { android.util.Log.w("lumbra", "TV home screen", e); }
        }, "home").start();
    }
    private static synchronized void publish(Context c) {
        List<String> v;
        try { v = Files.readAllLines(new File(c.getFilesDir(), "widget/list.txt").toPath(), StandardCharsets.UTF_8); } catch (IOException e) { v = Collections.emptyList(); }
        ContentResolver r = c.getContentResolver();
        Map<String, Long> present = new HashMap<>();
        Map<String, Long> removed = new HashMap<>();
        String[] columns = {WatchNextPrograms._ID, WatchNextPrograms.COLUMN_INTERNAL_PROVIDER_ID, WatchNextPrograms.COLUMN_BROWSABLE, WatchNextPrograms.COLUMN_LAST_PLAYBACK_POSITION_MILLIS};
        try (Cursor q = r.query(WatchNextPrograms.CONTENT_URI, columns, null, null, null)) {
            while (q != null && q.moveToNext()) {
                present.put(q.getString(1), q.getLong(0));
                // Removed by the user: it does not come back unless they go on watching it.
                if (q.getInt(2) == 0) removed.put(q.getString(1), q.getLong(3));
            }
        }
        long now = System.currentTimeMillis();
        for (int i = 2; i < v.size(); i++) {
            String[] p = v.get(i).split("\t", 5), o = p.length == 5 ? p[4].split("\t", 5) : new String[0];
            if (o.length < 5) continue;
            Long existing = present.remove(o[1]), removedAt = removed.get(o[1]);
            long position = Long.parseLong(p[1]), duration = Long.parseLong(p[2]);
            if (removedAt != null && removedAt == position) continue;
            ContentValues w = new ContentValues();
            w.put(WatchNextPrograms.COLUMN_INTERNAL_PROVIDER_ID, o[1]);
            w.put(WatchNextPrograms.COLUMN_TYPE, o[2].equals("movie") ? WatchNextPrograms.TYPE_MOVIE : WatchNextPrograms.TYPE_TV_SERIES);
            w.put(WatchNextPrograms.COLUMN_WATCH_NEXT_TYPE, position > 0 ? WatchNextPrograms.WATCH_NEXT_TYPE_CONTINUE : WatchNextPrograms.WATCH_NEXT_TYPE_NEXT);
            w.put(WatchNextPrograms.COLUMN_TITLE, p[3]);
            w.put(WatchNextPrograms.COLUMN_LAST_PLAYBACK_POSITION_MILLIS, position);
            w.put(WatchNextPrograms.COLUMN_DURATION_MILLIS, duration);
            w.put(WatchNextPrograms.COLUMN_LAST_ENGAGEMENT_TIME_UTC_MILLIS, now - i * 1000L);
            w.put(WatchNextPrograms.COLUMN_POSTER_ART_ASPECT_RATIO, WatchNextPrograms.ASPECT_RATIO_2_3);
            if (!o[3].isEmpty()) w.put(WatchNextPrograms.COLUMN_POSTER_ART_URI, o[3]);
            w.put(WatchNextPrograms.COLUMN_INTENT_URI, new Intent(c, OpenTitle.class).putExtra("line", p[4]).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).toUri(Intent.URI_INTENT_SCHEME));
            if (existing != null && removedAt == null) { r.update(TvContract.buildWatchNextProgramUri(existing), w, null, null); continue; }
            if (existing != null) r.delete(TvContract.buildWatchNextProgramUri(existing), null, null);
            r.insert(WatchNextPrograms.CONTENT_URI, w);
        }
        // What is no longer being watched.
        for (long id : present.values()) r.delete(TvContract.buildWatchNextProgramUri(id), null, null);
    }
}
