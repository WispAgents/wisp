package dev.trywisp.mobile;

import java.util.Map;
import org.json.JSONObject;

/**
 * When the foreground service (TunnelService) runs, and what its notification says (ADR-0065 §3.6, ADR-0178):
 * <ul>
 *   <li>while the page watches tasks on the computer it has open (running, asking, waiting on an approval), whatever
 *       the computer: the page keeps its event stream in the background and posts the notification when one ends or
 *       asks. Its words are the page's ({@code watchTasks}), so they say how many tasks on which computer;</li>
 *   <li>else while an SSH computer without a push channel is connected or connecting, with the user's *Stay
 *       connected* switch on: *Connected to* only once its tunnel is up, *Connecting to* before (R2-08).</li>
 * </ul>
 * A grid computer with nothing running holds nothing: no notification sits there for an idle cloud box.
 */
final class Stay {
    private Stay() {}

    /** The service's notification, or null when it shouldn't run. */
    static final class Notice {
        final String title;
        final String text;

        Notice(String title, String text) {
            this.title = title;
            this.text = text;
        }

        @Override
        public boolean equals(Object o) {
            return o instanceof Notice && ((Notice) o).title.equals(title) && ((Notice) o).text.equals(text);
        }

        @Override
        public int hashCode() {
            return title.hashCode() * 31 + text.hashCode();
        }
    }

    static final String HOLD_TEXT = "Stays open so wisp can tell you when a task needs you";

    private static boolean holds(JSONObject c) {
        return c != null && "ssh".equals(c.optString("kind")) && !c.optBoolean("push", false);
    }

    /**
     * @param watchTitle the page's words while it watches tasks ('' when it watches none)
     * @param held the saved computer of each tunnel not failed, with its state (connecting, ready)
     */
    static Notice decide(boolean stayConnected, String watchTitle, String watchText, Map<JSONObject, String> held) {
        if (watchTitle != null && !watchTitle.isEmpty()) return new Notice(watchTitle, watchText == null ? "" : watchText);
        if (!stayConnected) return null;
        int ready = 0;
        int connecting = 0;
        String readyName = "";
        String connectingName = "";
        for (Map.Entry<JSONObject, String> e : held.entrySet()) {
            if (!holds(e.getKey())) continue;
            String name = e.getKey().optString("name", "");
            if ("ready".equals(e.getValue())) {
                ready++;
                readyName = name;
            } else {
                connecting++;
                connectingName = name;
            }
        }
        if (ready > 0) return new Notice(ready > 1 ? "Connected to " + ready + " computers" : readyName.isEmpty() ? "Connected" : "Connected to " + readyName, HOLD_TEXT);
        if (connecting > 0) return new Notice(connecting > 1 ? "Connecting to " + connecting + " computers" : connectingName.isEmpty() ? "Connecting" : "Connecting to " + connectingName, HOLD_TEXT);
        return null;
    }
}
