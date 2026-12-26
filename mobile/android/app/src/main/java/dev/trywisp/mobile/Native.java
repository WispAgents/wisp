package dev.trywisp.mobile;

/** The app's Rust (apps/native/phone/src/lib.rs). Its library is loaded before the first of these is called. */
final class Native {
    private Native() {}

    /** Hears each call the app makes, on whichever thread it makes it. */
    interface Line {
        void call(long n, String name, String args);
    }

    static native void host(Line line);

    static native void answer(long n, boolean fine, String body);

    static native void event(String name, String body);

    /** What the microphone hears, 16-bit and one channel; none of it once it's taken away. */
    static native void sound(int rate, short[] part, int len);

    /** What a call's agent says next, 16-bit and one channel. False: there is no call. */
    static native boolean speak(int rate, short[] part);
}
