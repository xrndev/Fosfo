package app.lumbra;

import android.app.Activity;
import android.content.Context;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.graphics.ImageFormat;
import android.hardware.camera2.CameraAccessException;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.media.Image;
import android.media.ImageReader;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.util.Log;
import android.util.Size;
import android.view.Gravity;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.widget.FrameLayout;
import android.widget.TextView;
import java.nio.ByteBuffer;
import java.util.Arrays;

/** Reads another device's code with the camera. The images are not stored and never leave here. */
public final class Scanner extends Activity implements SurfaceHolder.Callback {
    static { System.loadLibrary("lumbra"); }
    /** True if the image, in greys, contains a Lumbra code; Rust already keeps it. */
    private static native boolean read(byte[] grey, int width, int height, int stride);

    private SurfaceView view;
    private CameraDevice camera;
    private ImageReader reader;
    private HandlerThread thread;
    private Handler handler;
    private Size size;
    private String cameraId;
    private boolean ready, opening;

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        FrameLayout f = new FrameLayout(this);
        f.setBackgroundColor(Color.BLACK);
        view = new SurfaceView(this);
        TextView t = new TextView(this);
        t.setText(getIntent().getStringExtra("text"));
        t.setTextColor(Color.WHITE);
        t.setTextSize(18);
        t.setGravity(Gravity.CENTER);
        int m = (int) (24 * getResources().getDisplayMetrics().density);
        t.setPadding(m, 3 * m, m, m);
        if (!choose()) { finish(); return; }
        // The sensor lies on its side: in portrait, the long side runs from top to bottom.
        int w = getResources().getDisplayMetrics().widthPixels;
        f.addView(view, new FrameLayout.LayoutParams(w, w * size.getWidth() / size.getHeight(), Gravity.CENTER));
        f.addView(t, new FrameLayout.LayoutParams(-1, -2, Gravity.TOP));
        setContentView(f);
        view.getHolder().setFixedSize(size.getWidth(), size.getHeight());
        view.getHolder().addCallback(this);
        if (checkSelfPermission("android.permission.CAMERA") != PackageManager.PERMISSION_GRANTED) requestPermissions(new String[] {"android.permission.CAMERA"}, 1);
    }
    /** The rear camera, or whichever there is, with a medium-sized image. */
    private boolean choose() {
        CameraManager c = (CameraManager) getSystemService(Context.CAMERA_SERVICE);
        try {
            for (String id : c.getCameraIdList()) {
                CameraCharacteristics k = c.getCameraCharacteristics(id);
                StreamConfigurationMap map = k.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
                Integer facing = k.get(CameraCharacteristics.LENS_FACING);
                boolean back = facing != null && facing == CameraCharacteristics.LENS_FACING_BACK;
                if (map == null || (cameraId != null && !back)) continue;
                Size best = null;
                for (Size s : map.getOutputSizes(ImageFormat.YUV_420_888)) {
                    if (s.getWidth() <= 1280 && s.getHeight() <= 960 && (best == null || s.getWidth() * s.getHeight() > best.getWidth() * best.getHeight())) best = s;
                }
                if (best == null) continue;
                cameraId = id;
                size = best;
                if (back) break;
            }
        } catch (CameraAccessException | RuntimeException e) {
            Log.w("lumbra", "camera", e);
        }
        return cameraId != null;
    }
    @Override public void onRequestPermissionsResult(int n, String[] p, int[] r) {
        if (r.length > 0 && r[0] == PackageManager.PERMISSION_GRANTED) open(); else finish();
    }
    @Override public void surfaceCreated(SurfaceHolder h) {}
    @Override public void surfaceChanged(SurfaceHolder h, int f, int w, int a) { ready = true; open(); }
    @Override public void surfaceDestroyed(SurfaceHolder h) { ready = false; shut(); }
    @Override protected void onDestroy() { shut(); super.onDestroy(); }

    private void open() {
        if (!ready || opening || isFinishing() || checkSelfPermission("android.permission.CAMERA") != PackageManager.PERMISSION_GRANTED) return;
        opening = true;
        thread = new HandlerThread("camera");
        thread.start();
        handler = new Handler(thread.getLooper());
        reader = ImageReader.newInstance(size.getWidth(), size.getHeight(), ImageFormat.YUV_420_888, 2);
        reader.setOnImageAvailableListener(this::onImage, handler);
        try {
            ((CameraManager) getSystemService(Context.CAMERA_SERVICE)).openCamera(cameraId, new CameraDevice.StateCallback() {
                @Override public void onOpened(CameraDevice c) { camera = c; begin(c); }
                @Override public void onDisconnected(CameraDevice c) { c.close(); }
                @Override public void onError(CameraDevice c, int e) { Log.w("lumbra", "camera: " + e); c.close(); runOnUiThread(Scanner.this::finish); }
            }, handler);
        } catch (CameraAccessException | RuntimeException e) {
            Log.w("lumbra", "camera", e);
            finish();
        }
    }
    private void begin(CameraDevice c) {
        try {
            CaptureRequest.Builder p = c.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
            p.addTarget(view.getHolder().getSurface());
            p.addTarget(reader.getSurface());
            p.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE);
            c.createCaptureSession(Arrays.asList(view.getHolder().getSurface(), reader.getSurface()), new CameraCaptureSession.StateCallback() {
                @Override public void onConfigured(CameraCaptureSession s) {
                    try { s.setRepeatingRequest(p.build(), null, handler); } catch (CameraAccessException | RuntimeException e) { Log.w("lumbra", "camera", e); }
                }
                @Override public void onConfigureFailed(CameraCaptureSession s) { runOnUiThread(Scanner.this::finish); }
            }, handler);
        } catch (CameraAccessException | RuntimeException e) {
            // It was closed while opening.
            Log.w("lumbra", "camera", e);
        }
    }
    private void onImage(ImageReader r) {
        try (Image i = r.acquireLatestImage()) {
            if (i == null || isFinishing()) return;
            Image.Plane y = i.getPlanes()[0];
            ByteBuffer b = y.getBuffer();
            byte[] grey = new byte[b.remaining()];
            b.get(grey);
            if (read(grey, i.getWidth(), i.getHeight(), y.getRowStride())) runOnUiThread(this::finish);
        } catch (IllegalStateException e) {
            // The camera is closing.
        }
    }
    private void shut() {
        opening = false;
        if (camera != null) { camera.close(); camera = null; }
        if (thread != null) {
            thread.quitSafely();
            // So that no image is left half read.
            try { thread.join(500); } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
            thread = null;
        }
        if (reader != null) { reader.close(); reader = null; }
    }
}
