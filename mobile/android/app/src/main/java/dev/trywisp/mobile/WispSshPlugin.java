package dev.trywisp.mobile;

import android.content.SharedPreferences;
import java.security.KeyPair;
import org.json.JSONObject;

/**
 * The app's computers and what reaches them: every saved computer at once ({@link Computers}), connect({id}) with how
 * to reach it ({@link Reach}), disconnect({id}), this phone's keys ({@link Keys}), and the small things only Android can
 * do (the browser over the app, sharing, scanning a code). Events: `tunnel` {id, state, line} and `computers` (the list
 * changed). The tunnels are static, so they outlive the screen; {@link TunnelService} keeps the app up while it holds one.
 *
 * ADR-0065 §2: keys and device tokens are sealed with the Android Keystore's key ({@link KeystoreVault}); v1's key files
 * move in on the first start ({@link Keys#moveV1}). A computer scanned from the desktop's QR code carries its host key
 * `fingerprint`, pinned before the first connect ({@link HostTrust}); trustHostKey({id, fingerprint}) is *Trust the new
 * key*, after the app's confirmation. The foreground service runs only as {@link Stay} says.
 */
public class WispSshPlugin extends PhonePart {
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
    void load() {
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
    void resumed() {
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

    // A My Stuff app on an SSH computer (ADR-0199): its tunnel forwards the app's port too; {port} here. Off the UI
    // thread: binding and opening the forward touch the network.
    @PhoneMethod
    public void forward(PhoneCall call) {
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
    @PhoneMethod
    public void openExternal(PhoneCall call) {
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

    // Whether Google Play has a newer build for this person, whichever track they're on (ADR-0258). A build that isn't from
    // Play is refused there, and nothing is said.
    @PhoneMethod
    public void newerBuild(PhoneCall call) {
        com.google.android.play.core.appupdate.AppUpdateManagerFactory.create(getContext())
            .getAppUpdateInfo()
            .addOnSuccessListener(info -> {
                JSObject r = new JSObject();
                if (info.updateAvailability() == com.google.android.play.core.install.model.UpdateAvailability.UPDATE_AVAILABLE) {
                    r.put("build", info.availableVersionCode());
                    r.put("url", "https://play.google.com/store/apps/details?id=" + getContext().getPackageName());
                }
                call.resolve(r);
            })
            .addOnFailureListener(e -> call.reject("Couldn’t look for a newer build."));
    }

    // A sign-in page over the app (R1-14): a Custom Tab, so it sits in the app's task, says whose page it is, and goes
    // when the app comes back (closeInApp, or the grid's dev.trywisp.mobile:// link: MainActivity is singleTask, which
    // finishes what's above it). It was a full Chrome tab that stayed in Chrome after. The Custom Tabs protocol is the
    // intent's extras (androidx.browser only builds them), so no library: a browser without Custom Tabs opens it as a
    // plain page, still in the app's task.
    @PhoneMethod
    public void openInApp(PhoneCall call) {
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
        onScreen(call, a -> {
            try {
                a.startActivity(i);
                call.resolve();
            } catch (android.content.ActivityNotFoundException e) {
                call.reject("No browser on this phone.", e);
            }
        });
    }

    // The sign-in finished: the app comes back over its Custom Tab, which finishes (MainActivity is singleTask). Only
    // while the app's task is in front (its tab is): Android refuses the start otherwise, and nothing happens.
    @PhoneMethod
    public void closeInApp(PhoneCall call) {
        onScreen(call, a -> {
            try {
                a.startActivity(new android.content.Intent(a, MainActivity.class).addFlags(android.content.Intent.FLAG_ACTIVITY_CLEAR_TOP | android.content.Intent.FLAG_ACTIVITY_SINGLE_TOP));
            } catch (RuntimeException ignored) {
                // refused from the background: the user comes back by hand, as before
            }
            call.resolve();
        });
    }

    // Share: Android's own chooser. The System WebView has no navigator.share and the app carries no
    // Share plugin, so the page's Share was a silent copy. The chooser tells nothing of what was picked:
    // once it is open, it's shared.
    @PhoneMethod
    public void share(PhoneCall call) {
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
        onScreen(call, a -> {
            try {
                a.startActivity(chooser);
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
    @PhoneMethod
    public void scanCode(PhoneCall call) {
        MainActivity over = getActivity();
        if (over == null) {
            call.reject("Open wisp first.");
            return;
        }
        com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions options =
            new com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions.Builder()
                .setBarcodeFormats(com.google.mlkit.vision.barcode.common.Barcode.FORMAT_QR_CODE)
                .build();
        JSObject cancelled = new JSObject();
        cancelled.put("cancelled", true);
        try {
            com.google.mlkit.vision.codescanner.GmsBarcodeScanning.getClient(over, options)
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
    @PhoneMethod(slow = true)
    public void publicKey(PhoneCall call) {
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

    @PhoneMethod(slow = true)
    public void listKeys(PhoneCall call) {
        try {
            org.json.JSONArray list = new org.json.JSONArray();
            java.util.List<String> unreadable = new java.util.ArrayList<>();
            for (Keys.Info k : crypto().listOrCreate(unreadable)) list.put(json(k));
            JSObject r = new JSObject();
            r.put("keys", list);
            r.put("unreadable", new org.json.JSONArray(unreadable));
            call.resolve(r);
        } catch (Exception e) {
            call.reject("Couldn’t read this phone’s keys: " + e.getMessage(), e);
        }
    }

    @PhoneMethod(slow = true)
    public void createKey(PhoneCall call) {
        try {
            call.resolve(json(crypto().create(call.getString("name", "Key"))));
        } catch (Exception e) {
            call.reject("Couldn’t make a key: " + e.getMessage(), e);
        }
    }

    @PhoneMethod(slow = true)
    public void importKey(PhoneCall call) {
        try {
            call.resolve(json(crypto().importKey(call.getString("name", "Imported key"), call.getString("privateKey", ""), call.getString("passphrase"))));
        } catch (Exception e) {
            call.reject(e.getMessage() != null ? e.getMessage() : "Couldn’t read that key.", e);
        }
    }

    @PhoneMethod
    public void deleteKey(PhoneCall call) {
        try {
            keys().delete(call.getString("id"));
            call.resolve();
        } catch (Exception e) {
            call.reject(e.getMessage(), e);
        }
    }

    @PhoneMethod(slow = true)
    public void connect(PhoneCall call) {
        reachConnect(call);
    }

    @PhoneMethod
    public void disconnect(PhoneCall call) {
        reach.disconnect(call.getString("id", ""));
        restay();
        call.resolve();
    }

    /** The app was swiped away, or its service told to stop: nothing is held any more. */
    static void stopTunnel() {
        reach.stopAll();
        serving = false;
        stayFor = null;
        watchTitle = "";
    }

    // Never with a token or password in it (Computers keeps them out of the list).
    @PhoneMethod
    public void list(PhoneCall call) {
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

    @PhoneMethod
    public void secureGet(PhoneCall call) {
        try {
            String v = secrets().get(call.getString("key", ""));
            JSObject o = new JSObject();
            o.put("value", v == null ? JSONObject.NULL : v);
            call.resolve(o);
        } catch (Exception e) {
            call.reject("Couldn’t open the sealed store: " + e.getMessage(), e);
        }
    }

    @PhoneMethod
    public void secureSet(PhoneCall call) {
        try {
            secrets().set(call.getString("key", ""), call.getString("value", ""));
            call.resolve(new JSObject().put("set", true));
        } catch (Exception e) {
            call.reject("Couldn’t seal it: " + e.getMessage(), e);
        }
    }

    @PhoneMethod
    public void secureRemove(PhoneCall call) {
        try {
            secrets().remove(call.getString("key", ""));
            call.resolve();
        } catch (Exception e) {
            call.reject("Couldn’t open the sealed store: " + e.getMessage(), e);
        }
    }

    // A grid computer's token goes into the vault here; the answer (the saved entry) has none.
    @PhoneMethod
    public void saveComputer(PhoneCall call) {
        try {
            JSObject saved = JSObject.fromJSONObject(computers().save(call.getObject("computer")));
            notifyListeners("computers", new JSObject());
            restay(); // push paired or unpaired
            call.resolve(saved);
        } catch (Exception e) {
            call.reject(e.getMessage(), e);
        }
    }

    @PhoneMethod
    public void forgetComputer(PhoneCall call) {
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
    @PhoneMethod(slow = true)
    public void trustHostKey(PhoneCall call) {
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
    @PhoneMethod
    public void setStayConnected(PhoneCall call) {
        getContext().getSharedPreferences("wisp.stay", 0).edit().putBoolean(STAY, Boolean.TRUE.equals(call.getBoolean("on", false))).apply();
        restay();
        call.resolve(new JSObject().put("on", stayConnected()));
    }

    @PhoneMethod
    public void getStayConnected(PhoneCall call) {
        call.resolve(new JSObject().put("on", stayConnected()));
    }

    private boolean stayConnected() {
        return getContext().getSharedPreferences("wisp.stay", 0).getBoolean(STAY, false);
    }

    // Back with nothing left to close in the bundle: the app goes behind, its tunnels kept.
    @PhoneMethod
    public void leave(PhoneCall call) {
        onScreen(call, a -> {
            a.moveTaskToBack(true);
            call.resolve();
        });
    }

    private void reachConnect(PhoneCall call) {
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
    @PhoneMethod
    public void watchTasks(PhoneCall call) {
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
                TunnelService.stop(getContext());
            }
        }
    }

}
