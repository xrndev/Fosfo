package app.lumbra;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;

/** Lets the user choose a file and hands Rust a copy, which it deletes after reading. */
public final class PickFile extends Activity {
    static { System.loadLibrary("lumbra"); }
    /** Empty: it was not possible. */
    private static native void picked(String path);

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        // The device was rotated while already choosing.
        if (b != null) return;
        try {
            startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), 1);
        } catch (ActivityNotFoundException e) {
            android.util.Log.w("lumbra", "files", e);
            picked("");
            finish();
        }
    }
    @Override protected void onActivityResult(int what, int result, Intent d) {
        Uri u = result == RESULT_OK && d != null ? d.getData() : null;
        if (u != null) new Thread(() -> picked(copy(u)), "pick").start();
        finish();
    }
    private String copy(Uri u) {
        String n = "data.csv";
        try (Cursor c = getContentResolver().query(u, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst() && c.getString(0) != null) n = new File(c.getString(0)).getName();
        } catch (RuntimeException e) { android.util.Log.w("lumbra", "name", e); }
        File dir = new File(getCacheDir(), "import"), f = new File(dir, n);
        dir.mkdirs();
        try (InputStream i = getContentResolver().openInputStream(u)) {
            if (i == null) return "";
            Files.copy(i, f.toPath(), StandardCopyOption.REPLACE_EXISTING);
            return f.getPath();
        } catch (IOException | RuntimeException e) {
            android.util.Log.w("lumbra", "copy", e);
            return "";
        }
    }
}
