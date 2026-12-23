package dev.trywisp.mobile;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Intent;
import android.media.AudioFormat;
import android.media.AudioRecord;
import android.media.MediaRecorder;
import android.net.Uri;
import android.provider.MediaStore;
import androidx.core.content.FileProvider;
import java.io.File;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

/**
 * The camera for a picture that goes with a prompt, and the microphone for what's said into it. The words are made on
 * the computer (ADR-0220): only the sound leaves here. The picture is the camera app's, so wisp asks for no CAMERA
 * permission; declaring it would make the camera app refuse until it's granted.
 */
public final class Capture extends PhonePart {
    private static final int RATE = 16_000;
    private static final long KEEP_MS = 24 * 60 * 60 * 1000L; // one may still be on its way up

    /** {path} in the app's cache, or {cancelled}. */
    @PhoneMethod
    public void picture(PhoneCall call) {
        onScreen(call, a -> {
            File dir = new File(a.getCacheDir(), "captures");
            dir.mkdirs();
            File[] old = dir.listFiles();
            long cut = System.currentTimeMillis() - KEEP_MS;
            if (old != null) for (File f : old) if (f.lastModified() < cut) f.delete();
            File to = new File(dir, "Picture " + new SimpleDateFormat("yyyy-MM-dd HH.mm.ss", Locale.ROOT).format(new Date()) + ".jpg");
            Uri at = FileProvider.getUriForFile(a, a.getPackageName() + ".fileprovider", to);
            Intent i = new Intent(MediaStore.ACTION_IMAGE_CAPTURE).putExtra(MediaStore.EXTRA_OUTPUT, at);
            i.addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION | Intent.FLAG_GRANT_READ_URI_PERMISSION);
            i.setClipData(ClipData.newRawUri("", at)); // some camera apps get the grant only through it
            try {
                a.startFor(i, (code, data) -> {
                    if (code == Activity.RESULT_OK && to.length() > 0) {
                        call.resolve(new JSObject().put("path", to.getPath()));
                    } else {
                        to.delete();
                        call.resolve(new JSObject().put("cancelled", true));
                    }
                });
            } catch (ActivityNotFoundException e) {
                call.reject("No camera app on this phone.", e);
            }
        });
    }

    private volatile Thread hears;

    /** {on}: listens until told not to, or until the app goes behind. {denied} when wisp may not. */
    @PhoneMethod
    public void listen(PhoneCall call) {
        hears = null; // the one before ends by itself
        if (!Boolean.TRUE.equals(call.getBoolean("on", false))) {
            call.resolve();
            return;
        }
        onScreen(call, a -> a.askFor(Manifest.permission.RECORD_AUDIO, ok -> {
            if (ok) start(call);
            else call.resolve(new JSObject().put("denied", true));
        }));
    }

    @SuppressLint("MissingPermission") // askFor said yes just now
    private void start(PhoneCall call) {
        int least = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT);
        AudioRecord mic;
        try {
            mic = new AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, Math.max(least, RATE / 2));
            if (mic.getState() != AudioRecord.STATE_INITIALIZED) {
                mic.release();
                throw new IllegalStateException();
            }
            mic.startRecording();
        } catch (RuntimeException e) {
            call.reject("The microphone can’t be used now.", e);
            return;
        }
        Thread t = new Thread(() -> {
            short[] part = new short[RATE / 20];
            int n = 0;
            while (hears == Thread.currentThread() && (n = mic.read(part, 0, part.length)) > 0) Native.sound(RATE, part, n);
            mic.release();
            // taken away (a call came in), not told to stop: what was said so far stays
            if (n <= 0 && hears == Thread.currentThread()) Native.sound(RATE, part, 0);
        }, "wisp-mic");
        t.setDaemon(true);
        hears = t;
        t.start();
        call.resolve();
    }

    /** The mic isn't kept open behind another app. */
    @Override
    void paused() {
        if (hears == null) return;
        hears = null;
        Native.sound(RATE, new short[1], 0);
    }
}
