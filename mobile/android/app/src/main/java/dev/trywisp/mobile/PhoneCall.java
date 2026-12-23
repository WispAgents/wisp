package dev.trywisp.mobile;

import java.util.concurrent.atomic.AtomicBoolean;
import org.json.JSONArray;
import org.json.JSONObject;

/** One call from the app (apps/native/src/native.rs): its number and its JSON. Answered once; a second answer is dropped. */
public final class PhoneCall {
    private final long n;
    private final JSONObject args;
    private final AtomicBoolean done = new AtomicBoolean();

    PhoneCall(long n, JSONObject args) {
        this.n = n;
        this.args = args;
    }

    String getString(String k) {
        return getString(k, null);
    }

    String getString(String k, String or) {
        return args.opt(k) instanceof String s ? s : or;
    }

    int getInt(String k, int or) {
        return args.opt(k) instanceof Number x ? x.intValue() : or;
    }

    Boolean getBoolean(String k, Boolean or) {
        return args.opt(k) instanceof Boolean b ? b : or;
    }

    JSONObject getObject(String k) {
        return args.opt(k) instanceof JSONObject o ? o : new JSONObject();
    }

    JSONArray getArray(String k) {
        return args.opt(k) instanceof JSONArray a ? a : new JSONArray();
    }

    void resolve() {
        resolve(new JSObject());
    }

    void resolve(JSONObject o) {
        if (done.compareAndSet(false, true)) Native.answer(n, true, o.toString());
    }

    void reject(String why) {
        if (done.compareAndSet(false, true)) Native.answer(n, false, why == null || why.isEmpty() ? "That didn’t work." : why);
    }

    void reject(String why, Throwable cause) {
        if (cause != null) android.util.Log.w("wisp", cause.getClass().getSimpleName()); // never its words: they may name a key
        reject(why);
    }
}
