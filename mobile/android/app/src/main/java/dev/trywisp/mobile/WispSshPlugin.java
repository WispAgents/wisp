package dev.trywisp.mobile;

import android.content.SharedPreferences;
import android.webkit.WebView;
import com.getcapacitor.JSArray;
import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;
import java.security.KeyPair;
import org.json.JSONObject;

/**
 * The page's side of {@link Tunnel} and {@link Keys}: listKeys, createKey, importKey, deleteKey,
 * connect, status, disconnect, forgetHost, and a `line` event per `@@wisp …` line.
 *
 * One machine is connected at a time (the phone's 127.0.0.1:port can only lead to one wisp), so
 * connecting another stops the first; wisp and its agents keep running on both. The tunnel is
 * static so it outlives the page: the WebView leaves this page for wisp's own and comes back.
 * While one is connected, {@link TunnelService} keeps the app running in the background.
 *
 * v2 (the bundle in the APK, mobile/web): every saved computer at once. list, saveComputer,
 * forgetComputer ({@link Computers}); connect({id}) answers how to reach it ({@link Reach}), and
 * disconnect({id}) lets one go; leave sends the app to the background. Events: `tunnel` {id, state,
 * line}, `computers` (the list changed), `back` (Android's Back, when the bundle listens) and `open`
 * {target} (a tapped notification). Called with `host`, connect is still v1's single tunnel.
 *
 * ADR-0065 §2: keys and device tokens are sealed with the Android Keystore's key ({@link
 * KeystoreVault}); v1's key files move in on the first start ({@link Keys#moveV1}). A computer
 * scanned from the desktop's QR code carries its host key `fingerprint`, pinned before the first
 * connect ({@link HostTrust}); trustHostKey({id, fingerprint}) is *Trust the new key*, after the
 * page's confirmation. The foreground service runs only as {@link Stay} says (setStayConnected).
 */
@CapacitorPlugin(name = "WispSsh")
public class WispSshPlugin extends Plugin {
    private static Tunnel tunnel;
    private static String machineId = "";
    private static volatile String cloudOrigin; // the cloud computer the list opened (stayOpen)
    private static volatile WispSshPlugin self; // the page's plugin: v2's tunnels outlive a reload
    private static final Reach reach = new Reach((id, state, line) -> {
        WispSshPlugin p = self;
        if (p == null) return;
        JSObject ev = new JSObject();
        ev.put("id", id);
        ev.put("state", state);
        ev.put("line", line);
        p.notifyListeners("tunnel", ev);
        p.restay(); // a tunnel that gave up holds nothing; one that came up turns Connecting into Connected (R2-08)
    });
    private static volatile boolean serving; // TunnelService started for v2's computers
    private String template; // assets/wisp/bootstrap.sh
    private Keys keys;
    private static final String STAY = "on";

    @Override
    public void load() {
        self = this;
        // The first v2 start moves v1's key files and any kept token into the vault, before anything asks. Not the full
        // BouncyCastle provider (Bc): it held up the page's load by up to 2 s here, and a cloud-only phone never needs it.
        Thread t = new Thread(() -> {
            try {
                keys();
                computers().list();
            } catch (Exception ignored) {
                // tried again by the first call that needs them
            }
        }, "wisp-vault");
        t.setDaemon(true);
        t.start();
    }

    // Back from the background: check the tunnel now rather than when keep-alives give up.
    @Override
    protected void handleOnResume() {
        Tunnel t = tunnel;
        if (t != null) t.nudge();
        reach.nudgeAll();
        restay(); // a foreground start refused while the app was behind goes through now
    }

    private synchronized Keys keys() throws java.security.GeneralSecurityException, java.io.IOException {
        if (keys == null) {
            SealedVault vault = KeystoreVault.of(getContext());
            Keys.moveV1(new java.io.File(getContext().getFilesDir(), "keys"), vault);
            keys = new Keys(vault);
        }
        return keys;
    }

    /** {@link #keys()} for making, reading or using a key: the full BouncyCastle provider first (Bc). */
    private Keys crypto() throws java.security.GeneralSecurityException, java.io.IOException {
        Bc.ready();
        return keys();
    }

    private Computers computers() throws java.security.GeneralSecurityException, java.io.IOException {
        return Computers.of(getContext());
    }

    private static JSObject json(Keys.Info k) {
        JSObject o = new JSObject();
        o.put("id", k.id);
        o.put("name", k.name);
        o.put("source", k.source);
        o.put("type", net.schmizz.sshj.common.KeyType.fromKey(k.pub).toString());
        o.put("publicKey", Keys.authorizedKey(k.pub));
        o.put("fingerprint", Keys.fingerprint(k.pub));
        return o;
    }

    private SharedPreferences hosts() {
        return getContext().getSharedPreferences("wisp.hosts", 0);
    }

    private HostTrust.Known known() {
        SharedPreferences p = hosts();
        return new HostTrust.Known() {
            @Override
            public String get(String hostPort) {
                return p.getString(hostPort, null);
            }

            @Override
            public void put(String hostPort, String fingerprint) {
                p.edit().putString(hostPort, fingerprint).apply();
            }
        };
    }

    // A wisp Grid signed in to: its pages (the grid and <handle>.<grid>) load in the app.
    @PluginMethod
    public void allowGrid(PluginCall call) {
        Grid.allow(getContext(), call.getString("domain", ""));
        call.resolve();
    }

    // Into a cloud computer (no SSH): the app must still stay up in the background, or Android
    // freezes it once it's off screen and wisp's page never hears that a task finished or asks.
    // Called before leaving the list, while the app is on screen (a foreground service can't start
    // from the background). The list stops it again when it's back with no tunnel (disconnect).
    @PluginMethod
    public void stayOpen(PluginCall call) {
        cloudOrigin = Shared.originOf(call.getString("origin"));
        TunnelService.start(getContext(), call.getString("name", ""));
        call.resolve();
    }

    // A My Stuff app on an SSH computer (ADR-0199): its tunnel forwards the app's port too; {port} here. Off the UI
    // thread: binding and opening the forward touch the network.
    @PluginMethod
    public void forward(PluginCall call) {
        String id = call.getString("id", "");
        int port = call.getInt("port", 0);
        if (id.isEmpty() || port < 1 || port > 65535) {
            call.reject("Need a computer and a port.");
            return;
        }
        Thread t = new Thread(() -> {
            try {
                JSObject r = new JSObject();
                r.put("port", reach.forward(id, port));
                call.resolve(r);
            } catch (Exception e) {
                call.reject(e.getMessage() != null ? e.getMessage() : "Couldn’t open that port.", e);
            }
        }, "wisp-forward-ask");
        t.setDaemon(true);
        t.start();
    }

    // The grid's sign-in page goes to the browser: Google and others refuse embedded WebViews.
    @PluginMethod
    public void openExternal(PluginCall call) {
        String url = call.getString("url", "");
        if (!url.startsWith("https://") && !url.startsWith("http://")) {
            call.reject("Not a web address.");
            return;
        }
        android.content.Intent i = new android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(url));
        i.addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK);
        getContext().startActivity(i);
        call.resolve();
    }

    // A sign-in page over the app (R1-14): a Custom Tab, so it sits in the app's task, says whose page it is, and goes
    // when the app comes back (closeInApp, or the grid's dev.trywisp.mobile:// link: MainActivity is singleTask, which
    // finishes what's above it). It was a full Chrome tab that stayed in Chrome after. The Custom Tabs protocol is the
    // intent's extras (androidx.browser only builds them), so no library: a browser without Custom Tabs opens it as a
    // plain page, still in the app's task.
    @PluginMethod
    public void openInApp(PluginCall call) {
        String url = call.getString("url", "");
        if (!url.startsWith("https://") && !url.startsWith("http://")) {
            call.reject("Not a web address.");
            return;
        }
        android.content.Intent i = new android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(url));
        android.os.Bundle session = new android.os.Bundle();
        session.putBinder("android.support.customtabs.extra.SESSION", null); // marks it a Custom Tab
        i.putExtras(session);
        i.putExtra("android.support.customtabs.extra.TITLE_VISIBILITY", 1); // the page's title over its address
        i.putExtra("androidx.browser.customtabs.extra.SHARE_STATE", 2); // no Share in a sign-in
        getActivity().runOnUiThread(() -> {
            try {
                getActivity().startActivity(i);
                call.resolve();
            } catch (android.content.ActivityNotFoundException e) {
                call.reject("No browser on this phone.", e);
            }
        });
    }

    // The sign-in finished: the app comes back over its Custom Tab, which finishes (MainActivity is singleTask). Only
    // while the app's task is in front (its tab is): Android refuses the start otherwise, and nothing happens.
    @PluginMethod
    public void closeInApp(PluginCall call) {
        android.app.Activity a = getActivity();
        a.runOnUiThread(() -> {
            try {
                a.startActivity(new android.content.Intent(a, MainActivity.class).addFlags(android.content.Intent.FLAG_ACTIVITY_CLEAR_TOP | android.content.Intent.FLAG_ACTIVITY_SINGLE_TOP));
            } catch (RuntimeException ignored) {
                // refused from the background: the user comes back by hand, as before
            }
            call.resolve();
        });
    }

    // The page's theme on the system bars and the window behind it (Bars.java, R1-17): {color: its background as CSS
    // gives it, dark}.
    @PluginMethod
    public void systemBars(PluginCall call) {
        Integer color = Bars.parse(call.getString("color", ""));
        if (color == null) {
            call.reject("Not a colour.");
            return;
        }
        boolean dark = Boolean.TRUE.equals(call.getBoolean("dark", false));
        // keep: false while a sheet's scrim dims them (R2-19): painted, not kept for the next start
        boolean keep = !Boolean.FALSE.equals(call.getBoolean("keep", true));
        getActivity().runOnUiThread(() -> {
            Bars.apply(getActivity(), color, dark, keep);
            call.resolve();
        });
    }

    // Share: Android's own chooser. The System WebView has no navigator.share and the app carries no
    // Share plugin, so the page's Share was a silent copy. The chooser tells nothing of what was picked:
    // once it is open, it's shared.
    @PluginMethod
    public void share(PluginCall call) {
        String title = call.getString("title", "");
        String text = call.getString("text", "");
        String url = call.getString("url", "");
        String body = text.isEmpty() ? url : url.isEmpty() || text.contains(url) ? text : text + "\n" + url;
        if (body.isEmpty() && title.isEmpty()) {
            call.reject("Nothing to share.");
            return;
        }
        android.content.Intent send = new android.content.Intent(android.content.Intent.ACTION_SEND);
        send.setType("text/plain");
        send.putExtra(android.content.Intent.EXTRA_TEXT, body.isEmpty() ? title : body);
        if (!title.isEmpty()) send.putExtra(android.content.Intent.EXTRA_SUBJECT, title);
        android.content.Intent chooser = android.content.Intent.createChooser(send, title.isEmpty() ? null : title);
        getActivity().runOnUiThread(() -> {
            try {
                getActivity().startActivity(chooser);
                JSObject r = new JSObject();
                r.put("shared", true);
                call.resolve(r);
            } catch (android.content.ActivityNotFoundException e) {
                call.reject("No app takes a share.", e);
            }
        });
    }

    // Scan the desktop's *Add to your phone* QR: Google's code scanner (Play services draws the camera
    // screen, so the app asks for no CAMERA permission). {text} scanned, {cancelled} closed, {denied}
    // when the scanner module is missing or can't run: the page then asks for the address by hand.
    @PluginMethod
    public void scanCode(PluginCall call) {
        com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions options =
            new com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions.Builder()
                .setBarcodeFormats(com.google.mlkit.vision.barcode.common.Barcode.FORMAT_QR_CODE)
                .build();
        JSObject cancelled = new JSObject();
        cancelled.put("cancelled", true);
        try {
            com.google.mlkit.vision.codescanner.GmsBarcodeScanning.getClient(getActivity(), options)
                .startScan()
                .addOnSuccessListener(code -> {
                    String text = code.getRawValue();
                    if (text == null || text.isEmpty()) {
                        call.resolve(cancelled);
                        return;
                    }
                    JSObject r = new JSObject();
                    r.put("text", text);
                    call.resolve(r);
                })
                .addOnCanceledListener(() -> call.resolve(cancelled))
                .addOnFailureListener(e -> call.resolve(denied()));
        } catch (RuntimeException e) {
            call.resolve(denied()); // no Play services on this phone
        }
    }

    private static JSObject denied() {
        JSObject r = new JSObject();
        r.put("denied", true);
        return r;
    }

    // *Copy this phone's key* (ADR-0179 §1.2): the OpenSSH line of the key computer `id` signs in with (its keyId, else
    // the phone's first key, as sshTunnel picks it), for a computer that takes no password.
    @PluginMethod
    public void publicKey(PluginCall call) {
        try {
            org.json.JSONObject c = computers().get(call.getString("id", ""));
            String keyId = c != null ? c.optString("keyId", "") : "";
            for (Keys.Info k : crypto().listOrCreate()) {
                if (keyId.isEmpty() || k.id.equals(keyId)) {
                    call.resolve(new JSObject().put("publicKey", Keys.authorizedKey(k.pub)).put("fingerprint", Keys.fingerprint(k.pub)));
                    return;
                }
            }
            call.reject("This phone no longer has the key that computer used. Pick another under Keys on this phone.");
        } catch (Exception e) {
            call.reject("Couldn’t read this phone’s keys: " + e.getMessage(), e);
        }
    }

    @PluginMethod
    public void listKeys(PluginCall call) {
        try {
            JSArray list = new JSArray();
            java.util.List<String> unreadable = new java.util.ArrayList<>();
            for (Keys.Info k : crypto().listOrCreate(unreadable)) list.put(json(k));
            JSObject r = new JSObject();
            r.put("keys", list);
            r.put("unreadable", new JSArray(unreadable));
            call.resolve(r);
        } catch (Exception e) {
            call.reject("Couldn’t read this phone’s keys: " + e.getMessage(), e);
        }
    }

    @PluginMethod
    public void createKey(PluginCall call) {
        try {
            call.resolve(json(crypto().create(call.getString("name", "Key"))));
        } catch (Exception e) {
            call.reject("Couldn’t make a key: " + e.getMessage(), e);
        }
    }

    @PluginMethod
    public void importKey(PluginCall call) {
        try {
            call.resolve(json(crypto().importKey(call.getString("name", "Imported key"), call.getString("privateKey", ""), call.getString("passphrase"))));
        } catch (Exception e) {
            call.reject(e.getMessage() != null ? e.getMessage() : "Couldn’t read that key.", e);
        }
    }

    @PluginMethod
    public void deleteKey(PluginCall call) {
        try {
            keys().delete(call.getString("id"));
            call.resolve();
        } catch (Exception e) {
            call.reject(e.getMessage(), e);
        }
    }

    @PluginMethod
    public void connect(PluginCall call) {
        if (!call.getData().has("host") && call.getData().has("id")) {
            reachConnect(call);
            return;
        }
        String host = call.getString("host", "").trim();
        String user = call.getString("user", "").trim();
        String script = call.getString("script", "");
        int sshPort = call.getInt("sshPort", 22);
        int port = call.getInt("port", 4477);
        if (host.isEmpty() || user.isEmpty() || script.isEmpty()) {
            call.reject("Need user@host and the bootstrap script.");
            return;
        }
        KeyPair kp;
        try {
            kp = crypto().load(call.getString("keyId"));
        } catch (Exception e) {
            call.reject("This machine’s key is gone: pick another one.", e);
            return;
        }
        synchronized (WispSshPlugin.class) {
            if (tunnel != null) tunnel.stop();
            machineId = call.getString("machineId", "");
            tunnel = new Tunnel(host, sshPort, user, call.getString("password"), port, script, kp, new HostTrust(known(), null), (text) -> {
                JSObject ev = new JSObject();
                ev.put("text", text);
                notifyListeners("line", ev);
                toPage(text);
            });
            tunnel.start();
        }
        TunnelService.start(getContext(), call.getString("name", host));
        call.resolve();
    }

    // wisp's own page (http://127.0.0.1:<port>) has no Capacitor bridge, but the app may show it
    // before the tunnel is up (from its cache): it hears the same lines as a `wisp-tunnel` event
    // (web/js/features/live.js), and reads where things are with window.wispAndroid.tunnel().
    private void toPage(String text) {
        if (getBridge() == null) return;
        WebView web = getBridge().getWebView();
        web.post(() -> {
            String url = web.getUrl();
            if (!Shared.isPage(url, pageOrigin())) return;
            web.evaluateJavascript("window.dispatchEvent(new CustomEvent('wisp-tunnel', { detail: " + JSONObject.quote(text) + " }))", null);
        });
    }

    /** Where wisp's page is on the computer open now, or null: the tunnel's port, or the cloud computer. */
    static String pageOrigin() {
        Tunnel t = tunnel;
        return t != null ? "http://127.0.0.1:" + t.port : cloudOrigin;
    }

    static boolean hasTunnel() {
        return tunnel != null;
    }

    /** wisp's page failed to load: check the tunnel now (a reconnect starts wisp again). */
    static void nudgeTunnel() {
        Tunnel t = tunnel;
        if (t != null) t.nudge();
    }

    /** {state, line}: the tunnel's state and its last progress line, for wisp's page as it opens. */
    static String pageState() {
        JSObject r = new JSObject();
        Tunnel t = tunnel;
        java.util.List<String> lines = t == null ? java.util.Collections.emptyList() : t.lines();
        r.put("state", t == null ? "idle" : t.state());
        r.put("line", lines.isEmpty() ? "" : lines.get(lines.size() - 1));
        return r.toString();
    }

    @PluginMethod
    public void forgetHost(PluginCall call) {
        hosts().edit().remove(call.getString("host", "") + ":" + call.getInt("sshPort", 22)).apply();
        call.resolve();
    }

    @PluginMethod
    public void status(PluginCall call) {
        JSObject r = new JSObject();
        Tunnel t = tunnel;
        r.put("state", t == null ? "idle" : t.state());
        r.put("machineId", machineId);
        r.put("port", t == null ? 4477 : t.port);
        r.put("lines", new JSArray(t == null ? java.util.Collections.emptyList() : t.lines()));
        call.resolve(r);
    }

    @PluginMethod
    public void disconnect(PluginCall call) {
        String id = call.getString("id");
        if (id != null) {
            reach.disconnect(id);
            restay();
            call.resolve();
            return;
        }
        stopTunnel();
        cloudOrigin = null;
        TunnelService.stop(getContext());
        call.resolve();
    }

    static void stopTunnel() {
        synchronized (WispSshPlugin.class) {
            if (tunnel != null) tunnel.stop();
            tunnel = null;
            machineId = "";
        }
        reach.stopAll();
        serving = false;
        stayFor = null;
        watchTitle = ""; // swiped away: the page that watched is gone
    }

    // ---- v2: the bundle reaches every computer at once ----

    // Never with a token or password in it (Computers keeps them out of the list).
    @PluginMethod
    public void list(PluginCall call) {
        try {
            call.resolve(new JSObject().put("computers", computers().list()));
        } catch (Exception e) {
            call.reject("Couldn’t read the saved computers: " + e.getMessage(), e);
        }
    }

    // The page's SecureStore (wisp Cloud's device token): sealed in the vault, never in web storage.
    // A reject here makes the page answer 'unsupported' and refuse the sign-in, so only reject on a real failure.
    private Secrets secrets() throws java.security.GeneralSecurityException, java.io.IOException {
        return new Secrets(KeystoreVault.of(getContext()));
    }

    @PluginMethod
    public void secureGet(PluginCall call) {
        try {
            String v = secrets().get(call.getString("key", ""));
            JSObject o = new JSObject();
            o.put("value", v == null ? JSONObject.NULL : v);
            call.resolve(o);
        } catch (Exception e) {
            call.reject("Couldn’t open the sealed store: " + e.getMessage(), e);
        }
    }

    @PluginMethod
    public void secureSet(PluginCall call) {
        try {
            secrets().set(call.getString("key", ""), call.getString("value", ""));
            call.resolve(new JSObject().put("set", true));
        } catch (Exception e) {
            call.reject("Couldn’t seal it: " + e.getMessage(), e);
        }
    }

    @PluginMethod
    public void secureRemove(PluginCall call) {
        try {
            secrets().remove(call.getString("key", ""));
            call.resolve();
        } catch (Exception e) {
            call.reject("Couldn’t open the sealed store: " + e.getMessage(), e);
        }
    }

    // A grid computer's token goes into the vault here; the answer (the saved entry) has none.
    @PluginMethod
    public void saveComputer(PluginCall call) {
        try {
            JSObject saved = JSObject.fromJSONObject(computers().save(call.getObject("computer", new JSObject())));
            notifyListeners("computers", new JSObject());
            restay(); // push paired or unpaired
            call.resolve(saved);
        } catch (Exception e) {
            call.reject(e.getMessage(), e);
        }
    }

    @PluginMethod
    public void forgetComputer(PluginCall call) {
        String id = call.getString("id", "");
        reach.disconnect(id);
        try {
            computers().forget(id);
        } catch (Exception e) {
            call.reject(e.getMessage(), e);
            return;
        }
        restay();
        notifyListeners("computers", new JSObject());
        call.resolve();
    }

    // *Trust the new key*, after the page's confirmation: only the fingerprint the refusal showed.
    @PluginMethod
    public void trustHostKey(PluginCall call) {
        String id = call.getString("id", "");
        String fp = call.getString("fingerprint", "");
        try {
            org.json.JSONObject c = computers().get(id);
            if (c == null || !"ssh".equals(c.optString("kind"))) {
                call.reject("No saved computer " + id + ".");
                return;
            }
            Bootstrap.Target t = Bootstrap.target(c.optString("target", ""), c.optInt("sshPort", 22));
            if (!HostTrust.trustNew(known(), HostTrust.hostPort(t.host, t.sshPort), fp, reach.refusedKey(id))) {
                call.reject("That isn’t the key this computer showed. Connect again to see it.");
                return;
            }
            // A pin from the QR code is replaced by the key the user just trusted.
            if (!c.optString("fingerprint").isEmpty()) computers().pin(id, fp);
            call.resolve();
        } catch (Exception e) {
            call.reject(e.getMessage(), e);
        }
    }

    // Settings → Phone → *Stay connected* (off until the user turns it on).
    @PluginMethod
    public void setStayConnected(PluginCall call) {
        getContext().getSharedPreferences("wisp.stay", 0).edit().putBoolean(STAY, Boolean.TRUE.equals(call.getBoolean("on", false))).apply();
        restay();
        call.resolve(new JSObject().put("on", stayConnected()));
    }

    @PluginMethod
    public void getStayConnected(PluginCall call) {
        call.resolve(new JSObject().put("on", stayConnected()));
    }

    private boolean stayConnected() {
        return getContext().getSharedPreferences("wisp.stay", 0).getBoolean(STAY, false);
    }

    // Back with nothing left to close in the bundle: the app goes behind, its tunnels kept.
    @PluginMethod
    public void leave(PluginCall call) {
        getActivity().runOnUiThread(() -> getActivity().moveTaskToBack(true));
        call.resolve();
    }

    private void reachConnect(PluginCall call) {
        String id = call.getString("id", "");
        org.json.JSONObject c;
        Computers cs;
        try {
            cs = computers();
            c = cs.get(id);
        } catch (Exception e) {
            call.reject("Couldn’t read the saved computers: " + e.getMessage(), e);
            return;
        }
        if (c == null) {
            call.reject("No saved computer " + id + "."); // forgotten meanwhile
            return;
        }
        String name = c.optString("name", id);
        if ("grid".equals(c.optString("kind"))) {
            try {
                call.resolve(JSObject.fromJSONObject(cs.gridReached(id))); // the device token leaves the vault only here
            } catch (org.json.JSONException e) {
                call.reject(e.getMessage(), e);
            }
            return;
        }
        try {
            reach.connect(id, name, sshTunnel(id, name, c, call.getString("password")), call);
            restay();
        } catch (Exception e) {
            call.reject(e.getMessage() != null ? e.getMessage() : e.toString(), e);
        }
    }

    private Tunnel sshTunnel(String id, String name, org.json.JSONObject c, String password) throws Exception {
        Bootstrap.Target t = Bootstrap.target(c.optString("target", ""), c.optInt("sshPort", 22));
        if (t.user.isEmpty() || t.host.isEmpty()) throw new Exception("Add your user name: you@its-name");
        int port = c.optInt("port", 4477);
        String keyId = c.optString("keyId", "");
        if (keyId.isEmpty()) keyId = crypto().listOrCreate().get(0).id; // as v1's keyOf
        KeyPair kp = crypto().load(keyId);
        String script = Bootstrap.fill(template(), port, c.optString("command", ""));
        Tunnel[] box = new Tunnel[1];
        HostTrust trust = new HostTrust(known(), c.optString("fingerprint", ""));
        box[0] = Reach.tunnel(t.host, t.sshPort, t.user, password, port, script, kp, trust, (text) -> reach.line(id, name, box[0], text));
        return box[0];
    }

    private synchronized String template() throws java.io.IOException {
        if (template == null) {
            try (java.io.InputStream in = getContext().getAssets().open(Bootstrap.ASSET)) {
                template = new String(in.readAllBytes(), java.nio.charset.StandardCharsets.UTF_8);
            }
        }
        return template;
    }

    // The foreground service, as Stay says: while the page watches tasks on the computer it has open (watchTasks), or
    // an SSH computer without push is held with the user's Stay connected switch on (v1 ran it whenever a computer was
    // connected). Its notification says which, in true words: Connecting until a tunnel is up (R2-08).
    private static volatile Stay.Notice stayFor;
    private static volatile String watchTitle = "";
    private static volatile String watchText = "";

    // The page's tasks on the computer it has open: running, asking, waiting on an approval (ADR-0178). Its words
    // ('' when none is left): *Watching 1 task on Your cloud wisp*. Called while the app is in front when a task starts
    // (a foreground service can't start from behind); ending one from behind is fine.
    @PluginMethod
    public void watchTasks(PluginCall call) {
        watchTitle = call.getString("title", "");
        watchText = call.getString("text", "");
        restay();
        call.resolve();
    }

    private void restay() {
        java.util.Map<org.json.JSONObject, String> held = new java.util.LinkedHashMap<>();
        try {
            Computers cs = computers();
            for (java.util.Map.Entry<String, String> e : reach.states().entrySet()) {
                org.json.JSONObject c = cs.get(e.getKey());
                if (c != null) held.put(c, e.getValue());
            }
        } catch (Exception ignored) {
            // nothing readable: nothing to hold
        }
        Stay.Notice want = Stay.decide(stayConnected(), watchTitle, watchText, held);
        synchronized (WispSshPlugin.class) {
            // TunnelService.isRunning: a start refused in the background is tried again here (on resume)
            if (want != null && (!serving || !TunnelService.isRunning() || !want.equals(stayFor))) {
                serving = true;
                stayFor = want;
                TunnelService.start(getContext(), want.title, want.text);
            } else if (want == null && serving) {
                serving = false;
                stayFor = null;
                if (tunnel == null && cloudOrigin == null) TunnelService.stop(getContext()); // v1's page holds its own
            }
        }
    }

    /** Android's Back: true when the bundle listens for it (it closes what's open, or calls leave). */
    static boolean back() {
        WispSshPlugin p = self;
        if (p == null || !p.hasListeners("back")) return false;
        p.notifyListeners("back", new JSObject());
        return true;
    }

    /** Whether the bundle (v2) takes Back: its gesture's progress goes to the page too (predictive Back). */
    static boolean takesBack() {
        WispSshPlugin p = self;
        return p != null && p.hasListeners("back");
    }

    /** A tapped notification (Notifications.schedule): kept until the bundle listens, on a cold start. */
    static void opened(String target) {
        WispSshPlugin p = self;
        if (p == null) return;
        JSObject ev = new JSObject();
        ev.put("target", target);
        p.notifyListeners("open", ev, true);
    }
}
