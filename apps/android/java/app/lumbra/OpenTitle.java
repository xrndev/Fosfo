package app.lumbra;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;

/** Opens in Lumbra the title tapped in the widget, a notification or the TV home screen, whether the app is running or not. */
public final class OpenTitle extends Activity {
    static { System.loadLibrary("lumbra"); }
    private static native void open(String line);

    private boolean published(String s) {
        for (String f : new String[] {"widget/list.txt", "reminders.txt"}) try {
            for (String l : Files.readAllLines(new File(getFilesDir(), f).toPath(), StandardCharsets.UTF_8)) if (l.endsWith("\t" + s)) return true;
        } catch (IOException e) { /* There may be none. */ }
        return false;
    }
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        String s = getIntent().getStringExtra("line");
        // Any app can call here: only what Lumbra has put outside is valid.
        if (b == null && s != null && published(s)) open(s);
        Intent i = getPackageManager().getLaunchIntentForPackage(getPackageName());
        if (i != null) startActivity(i);
        finish();
    }
}
