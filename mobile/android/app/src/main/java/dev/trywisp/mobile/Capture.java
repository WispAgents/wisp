package dev.trywisp.mobile;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Intent;
import android.media.AudioAttributes;
import android.media.AudioDeviceInfo;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioRecord;
import android.media.AudioTrack;
import android.media.MediaRecorder;
import android.media.audiofx.AcousticEchoCanceler;
import android.net.Uri;
import android.os.Build;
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

    private volatile Thread says;

    /** {on}: plays what the app says until told not to: a voice heard before it's picked (ADR-0271). No microphone. */
    @PhoneMethod
    public void say(PhoneCall call) {
        says = null;
        // a call has the speaker, and what it plays is the call's
        if (!Boolean.TRUE.equals(call.getBoolean("on", false)) || talks != null) {
            call.resolve();
            return;
        }
        AudioTrack out;
        try {
            out = speaker(AudioAttributes.USAGE_MEDIA, AudioManager.AUDIO_SESSION_ID_GENERATE);
        } catch (RuntimeException e) {
            call.reject("The speaker can’t be used now.", e);
            return;
        }
        Thread t = new Thread(() -> {
            short[] part = new short[VOICE / 100];
            while (says == Thread.currentThread() && Native.speak(VOICE, part) && out.write(part, 0, part.length) > 0) {}
            out.pause();
            out.flush();
            out.release();
        }, "wisp-voice");
        t.setDaemon(true);
        says = t;
        t.start();
        call.resolve();
    }

    private static AudioTrack speaker(int usage, int session) {
        int least = AudioTrack.getMinBufferSize(VOICE, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT);
        AudioTrack out = new AudioTrack.Builder()
            .setAudioAttributes(new AudioAttributes.Builder().setUsage(usage).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
            .setAudioFormat(new AudioFormat.Builder().setSampleRate(VOICE).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).setEncoding(AudioFormat.ENCODING_PCM_16BIT).build())
            .setBufferSizeInBytes(least)
            .setSessionId(session)
            .build();
        out.play();
        return out;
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

    // a call (ADR-0242): both ways at once, and the phone takes what it plays out of what it hears

    private static final int VOICE = 48_000;
    private volatile Thread talks;
    private volatile Thread speaks;
    private volatile boolean behind;

    /** {on}: hears and speaks until told not to. {denied} when wisp may not. */
    @PhoneMethod
    public void talk(PhoneCall call) {
        boolean was = talks != null;
        says = null;
        talks = null;
        speaks = null;
        if (!Boolean.TRUE.equals(call.getBoolean("on", false))) {
            if (was) route(false);
            call.resolve();
            return;
        }
        onScreen(call, a -> a.askFor(Manifest.permission.RECORD_AUDIO, ok -> {
            if (ok) converse(call);
            else call.resolve(new JSObject().put("denied", true));
        }));
    }

    @SuppressLint("MissingPermission") // askFor said yes just now
    private AudioRecord hearing() {
        int least = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT);
        AudioRecord mic = new AudioRecord(MediaRecorder.AudioSource.VOICE_COMMUNICATION, RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, Math.max(least, RATE / 4));
        if (mic.getState() != AudioRecord.STATE_INITIALIZED) {
            mic.release();
            throw new IllegalStateException();
        }
        mic.startRecording();
        return mic;
    }

    private void converse(PhoneCall call) {
        AudioRecord first;
        AudioTrack out;
        try {
            route(true);
            first = hearing();
        } catch (RuntimeException e) {
            route(false);
            call.reject("The microphone can’t be used now.", e);
            return;
        }
        try {
            out = speaker(AudioAttributes.USAGE_VOICE_COMMUNICATION, first.getAudioSessionId());
        } catch (RuntimeException e) {
            first.release(); // it already records
            route(false);
            call.reject("The speaker can’t be used now.", e);
            return;
        }
        Thread hear = new Thread(() -> heard(first), "wisp-call-mic");
        Thread speak = new Thread(() -> {
            android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_URGENT_AUDIO);
            short[] part = new short[VOICE / 100];
            while (speaks == Thread.currentThread() && Native.speak(VOICE, part) && out.write(part, 0, part.length) > 0) {}
            out.pause();
            out.flush();
            out.release();
        }, "wisp-call-voice");
        hear.setDaemon(true);
        speak.setDaemon(true);
        talks = hear;
        speaks = speak;
        hear.start();
        speak.start();
        call.resolve();
    }

    /** The microphone while the call goes on. Behind another app it's let go, and quiet stands in for it. */
    private void heard(AudioRecord mic) {
        AcousticEchoCanceler echo = clean(mic);
        short[] part = new short[RATE / 50];
        while (talks == Thread.currentThread()) {
            if (behind || mic == null) {
                if (mic != null) {
                    if (echo != null) echo.release();
                    mic.release();
                    mic = null;
                }
                if (!behind) {
                    try {
                        mic = hearing();
                        echo = clean(mic);
                        continue;
                    } catch (RuntimeException e) {
                        mic = null; // another app has it: asked again in a moment
                    }
                }
                Native.sound(RATE, new short[part.length], part.length);
                android.os.SystemClock.sleep(behind ? 20 : 200);
                continue;
            }
            int n = mic.read(part, 0, part.length);
            if (n > 0) {
                Native.sound(RATE, part, n);
            } else {
                mic.release();
                mic = null;
            }
        }
        if (echo != null) echo.release();
        if (mic != null) mic.release();
    }

    /** Most phones cancel by the source alone; this asks for it where they don't. */
    private static AcousticEchoCanceler clean(AudioRecord mic) {
        AcousticEchoCanceler c = AcousticEchoCanceler.isAvailable() ? AcousticEchoCanceler.create(mic.getAudioSessionId()) : null;
        if (c != null) c.setEnabled(true);
        return c;
    }

    /** Out loud, unless headphones are on: a call with an agent isn't held to the ear. */
    @SuppressWarnings("deprecation")
    private void route(boolean on) {
        AudioManager m = getContext().getSystemService(AudioManager.class);
        m.setMode(on ? AudioManager.MODE_IN_COMMUNICATION : AudioManager.MODE_NORMAL);
        if (Build.VERSION.SDK_INT >= 31) {
            m.clearCommunicationDevice();
            AudioDeviceInfo loud = null;
            for (AudioDeviceInfo d : m.getAvailableCommunicationDevices()) {
                int t = d.getType();
                if (t == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER) {
                    if (loud == null) loud = d;
                } else if (t != AudioDeviceInfo.TYPE_BUILTIN_EARPIECE) {
                    loud = d;
                }
            }
            if (on && loud != null) m.setCommunicationDevice(loud);
        } else {
            m.setSpeakerphoneOn(on && !m.isWiredHeadsetOn() && !m.isBluetoothScoOn());
        }
    }

    @Override
    void resumed() {
        behind = false;
    }

    /** The mic isn't kept open behind another app. */
    @Override
    void paused() {
        behind = true;
        if (hears == null) return;
        hears = null;
        Native.sound(RATE, new short[1], 0);
    }
}
