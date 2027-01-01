package app.lumbra;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;
import android.speech.RecognizerIntent;
import java.util.List;

/** Dictates a search with the device's recogniser, which does the listening: Lumbra only receives the text. */
public final class VoiceInput extends Activity {
    static { System.loadLibrary("lumbra"); }
    private static native void heard(String text);

    private static Intent request() { return new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH); }
    static boolean available(Context c) { return request().resolveActivity(c.getPackageManager()) != null; }

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        // The device was rotated while already listening.
        if (b != null) return;
        Intent i = request().putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_WEB_SEARCH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE, getIntent().getStringExtra("text")).putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1);
        try {
            startActivityForResult(i, 1);
        } catch (ActivityNotFoundException | SecurityException e) {
            android.util.Log.w("lumbra", "voice", e);
            finish();
        }
    }
    @Override protected void onActivityResult(int what, int result, Intent d) {
        List<String> v = result == RESULT_OK && d != null ? d.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS) : null;
        if (v != null && !v.isEmpty()) heard(v.get(0));
        finish();
    }
}
