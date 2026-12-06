package dev.trywisp.mobile;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import java.util.LinkedHashMap;
import java.util.Map;
import org.json.JSONObject;
import org.junit.Test;

public class StayTest {
    private static JSONObject c(String kind, boolean push, String name) throws Exception {
        return new JSONObject().put("id", name).put("kind", kind).put("push", push).put("name", name);
    }

    private static Map<JSONObject, String> held(Object... pairs) {
        Map<JSONObject, String> m = new LinkedHashMap<>();
        for (int i = 0; i < pairs.length; i += 2) m.put((JSONObject) pairs[i], (String) pairs[i + 1]);
        return m;
    }

    private static String title(Stay.Notice n) {
        return n == null ? null : n.title;
    }

    // ADR-0065 §3.6: the SSH half runs only while an SSH computer without push is held, and only with the user's Stay
    // connected switch (v1 ran it whenever connected).
    @Test
    public void theSshHalfRunsOnlyForAnSshComputerWithoutPushAndTheSwitchOn() throws Exception {
        assertEquals("Connected to mac", title(Stay.decide(true, "", "", held(c("ssh", false, "mac"), "ready"))));
        assertNull("the switch is off", Stay.decide(false, "", "", held(c("ssh", false, "mac"), "ready")));
        assertNull("push carries the alerts", Stay.decide(true, "", "", held(c("ssh", true, "mac"), "ready")));
        assertNull("a grid computer with nothing watched holds nothing", Stay.decide(true, "", "", held(c("grid", false, "cloud"), "ready")));
        assertNull("nothing connected", Stay.decide(true, "", "", held()));
        assertEquals("one of several is enough", "Connected to mac", title(Stay.decide(true, "", "", held(c("grid", false, "cloud"), "ready", c("ssh", true, "pi"), "ready", c("ssh", false, "mac"), "ready"))));
        assertEquals("Connected to 2 computers", title(Stay.decide(true, "", "", held(c("ssh", false, "a"), "ready", c("ssh", false, "b"), "ready"))));
    }

    // R2-08: a host never reached said *Connected to 10.255.255.1*. Connecting until its tunnel is up.
    @Test
    public void itSaysConnectingUntilATunnelIsUp() throws Exception {
        assertEquals("Connecting to 10.255.255.1", title(Stay.decide(true, "", "", held(c("ssh", false, "10.255.255.1"), "connecting"))));
        assertEquals("one up wins", "Connected to mac", title(Stay.decide(true, "", "", held(c("ssh", false, "10.255.255.1"), "connecting", c("ssh", false, "mac"), "ready"))));
    }

    // R2-02 (ADR-0178): the page watching tasks on the computer it has open keeps the app alive, whatever the computer
    // and the switch, in the page's words; nothing watched and no SSH held: no service, so no notification sits there.
    @Test
    public void watchedTasksHoldTheAppInThePagesWords() throws Exception {
        Stay.Notice n = Stay.decide(false, "Watching 1 task on Your cloud wisp", "wisp tells you when it finishes or asks", held());
        assertEquals("Watching 1 task on Your cloud wisp", n.title);
        assertEquals("wisp tells you when it finishes or asks", n.text);
        assertEquals("watching wins over an SSH computer held", "Watching 2 tasks on mac", title(Stay.decide(true, "Watching 2 tasks on mac", "x", held(c("ssh", false, "mac"), "ready"))));
        assertNull("the last one ended: nothing", Stay.decide(false, "", "", held(c("grid", false, "cloud"), "ready")));
    }
}
