package dev.trywisp.mobile;

import android.content.Context;
import org.json.JSONObject;

/** A part of the phone's side: its {@link PhoneMethod}s are the calls it takes. */
public abstract class PhonePart {
    /** Once, when the app starts. */
    void load() {}

    /** The app is in front again. */
    void resumed() {}

    /** The app is behind. */
    void paused() {}

    protected final Context getContext() {
        return Phone.app();
    }

    /** The app's one screen; null while there's none, as when only its service runs. */
    protected final MainActivity getActivity() {
        return Phone.screen();
    }

    /** On the thread that draws, with the screen; answers for it when there's none. */
    protected final void onScreen(PhoneCall call, java.util.function.Consumer<MainActivity> does) {
        MainActivity a = getActivity();
        if (a == null) call.reject("Open wisp first.");
        else a.runOnUiThread(() -> does.accept(a));
    }

    protected final void notifyListeners(String event, JSONObject v) {
        Phone.tell(event, v);
    }
}
