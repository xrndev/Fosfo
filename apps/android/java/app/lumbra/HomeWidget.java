package app.lumbra;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.res.Resources;
import android.graphics.BitmapFactory;
import android.net.Uri;
import android.os.Bundle;
import android.view.View;
import android.widget.RemoteViews;
import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Collections;
import java.util.List;

/** "Continue watching" on the home screen. Draws what the app left written in the widget folder. */
public final class HomeWidget extends AppWidgetProvider {
    private static final int MAX = 4;

    @Override public void onUpdate(Context c, AppWidgetManager m, int[] ids) { for (int id : ids) draw(c, m, id); }
    @Override public void onAppWidgetOptionsChanged(Context c, AppWidgetManager m, int id, Bundle b) { draw(c, m, id); }
    static void refresh(Context c) {
        AppWidgetManager m = AppWidgetManager.getInstance(c);
        if (m != null) for (int id : m.getAppWidgetIds(new ComponentName(c, HomeWidget.class))) draw(c, m, id);
    }

    /** First line, the title; second, what to say if there is nothing; then one title per line: percentage, position and duration in milliseconds, name and what OpenTitle receives. */
    private static void draw(Context c, AppWidgetManager m, int id) {
        File dir = new File(c.getFilesDir(), "widget");
        List<String> v;
        try { v = Files.readAllLines(new File(dir, "list.txt").toPath(), StandardCharsets.UTF_8); } catch (IOException e) { v = Collections.emptyList(); }
        Resources r = c.getResources();
        RemoteViews w = new RemoteViews(c.getPackageName(), find(r, "layout", "widget"));
        w.setTextViewText(find(r, "id", "title"), v.isEmpty() ? "Lumbra" : v.get(0));
        w.setTextViewText(find(r, "id", "empty"), v.size() > 1 ? v.get(1) : "");
        int flags = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
        Intent open = c.getPackageManager().getLaunchIntentForPackage(c.getPackageName());
        if (open != null) w.setOnClickPendingIntent(find(r, "id", "background"), PendingIntent.getActivity(c, 0, open, flags));
        // How many fit without distortion, depending on the width and height the user has given it.
        Bundle o = m.getAppWidgetOptions(id);
        int width = o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 250), height = Math.max(60, o.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 150) - 45);
        int fit = Math.max(1, Math.min(MAX, Math.round((width - 20) / (height / 1.5f + 8))));
        int shown = 0;
        for (int i = 0; i < MAX; i++) {
            String[] p = i + 2 < v.size() && i < fit ? v.get(i + 2).split("\t", 5) : new String[0];
            int box = find(r, "id", "item" + i);
            w.setViewVisibility(box, p.length == 5 ? View.VISIBLE : i < fit ? View.INVISIBLE : View.GONE);
            if (p.length < 5) continue;
            shown++;
            w.setImageViewBitmap(find(r, "id", "photo" + i), BitmapFactory.decodeFile(new File(dir, i + ".jpg").getPath()));
            w.setContentDescription(find(r, "id", "photo" + i), p[3]);
            w.setProgressBar(find(r, "id", "progress" + i), 100, Integer.parseInt(p[0]), false);
            w.setViewVisibility(find(r, "id", "progress" + i), p[0].equals("0") ? View.GONE : View.VISIBLE);
            Intent intent = new Intent(c, OpenTitle.class).setData(Uri.parse("lumbra-widget:" + i)).putExtra("line", p[4]).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            w.setOnClickPendingIntent(box, PendingIntent.getActivity(c, i + 1, intent, flags));
        }
        w.setViewVisibility(find(r, "id", "empty"), shown == 0 ? View.VISIBLE : View.GONE);
        m.updateAppWidget(id, w);
    }
    // There is no R class: it is built without the Gradle tools.
    private static int find(Resources r, String type, String name) { return r.getIdentifier(name, type, "app.lumbra"); }
}
