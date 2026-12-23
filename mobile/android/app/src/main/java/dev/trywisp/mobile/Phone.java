package dev.trywisp.mobile;

import android.content.Context;
import java.lang.reflect.Method;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * The line between wisp's native app (apps/native, libwisp_phone) and what only Android's own language can do: the
 * Keystore, SSH, notes, the camera and the microphone. The app calls by a number and a name with JSON; each call is
 * answered by its number. The iPhone's is mobile/ios/App/App/Phone.swift.
 */
final class Phone {
    static final String LIBRARY = "wisp_phone";
    private static Context app;
    private static volatile MainActivity screen;
    private static final Map<String, Method> calls = new HashMap<>();
    private static List<PhonePart> parts = List.of();
    private static final ExecutorService slow = Executors.newCachedThreadPool(r -> {
        Thread t = new Thread(r, "wisp-phone");
        t.setDaemon(true);
        return t;
    });

    private Phone() {}

    /** Before the page is made: the app asks for its computers as it starts. */
    static synchronized void start(MainActivity a) {
        screen = a;
        if (app != null) return;
        app = a.getApplicationContext();
        System.loadLibrary(LIBRARY); // first: a part may have news as it loads
        parts = List.of(new WispSshPlugin(), new Notifications(), new Capture());
        for (PhonePart p : parts) {
            for (Method m : p.getClass().getMethods()) if (m.isAnnotationPresent(PhoneMethod.class)) calls.put(m.getName(), m);
            p.load();
        }
        Native.host(Phone::call);
    }

    static Context app() {
        return app;
    }

    static MainActivity screen() {
        return screen;
    }

    static void gone(MainActivity a) {
        if (screen == a) screen = null;
    }

    static void front(boolean on) {
        for (PhonePart p : parts) if (on) p.resumed(); else p.paused();
    }

    static void tell(String event, JSONObject v) {
        if (app != null) Native.event(event, v.toString());
    }

    private static void call(long n, String name, String args) {
        PhoneCall call;
        try {
            // "null" and other bare words are no arguments
            call = new PhoneCall(n, args.startsWith("{") ? new JSONObject(args) : new JSONObject());
        } catch (JSONException e) {
            Native.answer(n, false, "That call made no sense.");
            return;
        }
        Method m = calls.get(name);
        if (m == null) {
            call.reject("This phone can’t do that yet.");
            return;
        }
        Runnable does = () -> {
            try {
                for (PhonePart p : parts) if (p.getClass() == m.getDeclaringClass()) m.invoke(p, call);
            } catch (ReflectiveOperationException e) {
                call.reject("That didn’t work.", e.getCause());
            }
        };
        if (m.getAnnotation(PhoneMethod.class).slow()) slow.execute(does); else does.run();
    }
}
