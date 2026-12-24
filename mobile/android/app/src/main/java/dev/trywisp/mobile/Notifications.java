package dev.trywisp.mobile;

import android.Manifest;
import android.content.SharedPreferences;
import android.os.Build;
import androidx.core.app.NotificationManagerCompat;
import org.json.JSONArray;
import org.json.JSONObject;

/** The app's notes, posted by {@link Alerts} on its Tasks channel. */
public class Notifications extends PhonePart {
    /** {notifications: [{id, title, body, extra}]}: extra is where a tap goes (a Target); id is the note's tag (the
     *  shell sends a task's id), so a later note under it replaces the earlier one. */
    @PhoneMethod
    public void schedule(PhoneCall call) {
        JSONArray list = call.getArray("notifications");
        JSONArray ids = new JSONArray();
        for (int i = 0; i < list.length(); i++) {
            JSONObject n = list.optJSONObject(i);
            if (n == null) continue;
            String tag = n.optString("id", Integer.toString(i));
            Object extra = n.opt("extra");
            String target = extra == null || extra == JSONObject.NULL ? null : extra.toString();
            Alerts.target(getContext(), tag, n.optString("title", "wisp"), n.optString("body", ""), target);
            ids.put(new JSObject().put("id", tag));
        }
        call.resolve(new JSObject().put("notifications", ids));
    }

    /** {notifications: [{id}]}: the notes posted under those tags go (their task was opened in the app). */
    @PhoneMethod
    public void removeDelivered(PhoneCall call) {
        JSONArray list = call.getArray("notifications");
        for (int i = 0; i < list.length(); i++) {
            JSONObject n = list.optJSONObject(i);
            String tag = n == null ? "" : n.optString("id", "");
            if (!tag.isEmpty()) Alerts.cancel(getContext(), tag);
        }
        call.resolve();
    }

    /** {display}: granted, denied, or prompt while Android can still ask. */
    @PhoneMethod
    public void checkPermissions(PhoneCall call) {
        call.resolve(new JSObject().put("display", state()));
    }

    @PhoneMethod
    public void requestPermissions(PhoneCall call) {
        if (Build.VERSION.SDK_INT < 33) {
            checkPermissions(call);
            return;
        }
        onScreen(call, a -> a.askFor(Manifest.permission.POST_NOTIFICATIONS, ok -> {
            asked().edit().putBoolean("asked", true).apply();
            if (ok) TunnelService.refresh(getContext()); // its note was dropped
            checkPermissions(call);
        }));
    }

    private SharedPreferences asked() {
        return getContext().getSharedPreferences("wisp.notify", 0);
    }

    // Android 13+ asks; before that it is the app's switch in Android's settings.
    private String state() {
        if (NotificationManagerCompat.from(getContext()).areNotificationsEnabled()) return "granted";
        return Build.VERSION.SDK_INT < 33 || asked().getBoolean("asked", false) ? "denied" : "prompt";
    }
}
