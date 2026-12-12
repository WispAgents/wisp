package dev.trywisp.mobile;

import android.Manifest;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.os.Build;
import android.os.Bundle;
import android.widget.Toast;
import android.webkit.JavascriptInterface;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebView;
import androidx.activity.BackEventCompat;
import androidx.activity.OnBackPressedCallback;
import androidx.activity.result.ActivityResultLauncher;
import androidx.activity.result.contract.ActivityResultContracts;
import androidx.core.app.NotificationManagerCompat;
import androidx.core.content.ContextCompat;
import androidx.core.splashscreen.SplashScreen;
import androidx.core.splashscreen.SplashScreenViewProvider;
import com.getcapacitor.BridgeActivity;
import org.json.JSONObject;

public class MainActivity extends BridgeActivity {
    private ActivityResultLauncher<String> askPermission;
    private ActivityResultLauncher<String> askMic;
    private Dictation dictation;
    private volatile boolean resumed;
    private boolean clearHistory; // after falling back to the list: Back mustn't return to the error
    private String openTask; // a tapped notification's task, opened once wisp's page has loaded
    private volatile Shared shared; // what the share sheet sent, until wisp's page takes it
    private volatile Shared taking; // …and while it reads the files
    // The launch screen stays over the app until the page has drawn its first screen (wispAndroid.painted()) and the
    // WebView has that frame, so a launch goes from the logo straight to wisp: before, the logo went at the first native
    // frame and the WebView sat blank until the page's script had run. It stays as a view on top (the exit listener),
    // not by holding the window's draws, which would stop the WebView drawing under it. Capped, so a page that never
    // says so can't keep the app hidden. UI thread only.
    private static final long SPLASH_CAP_MS = 2500;
    private SplashScreenViewProvider splash;
    private boolean painted;

    @Override
    public void onCreate(Bundle savedInstanceState) {
        registerPlugin(WispSshPlugin.class);
        registerPlugin(Notifications.class);
        // before super.onCreate (the splash library's rule)
        SplashScreen.installSplashScreen(this).setOnExitAnimationListener((provider) -> {
            splash = provider;
            if (painted) dropSplash();
            else provider.getView().postDelayed(this::dropSplash, SPLASH_CAP_MS);
        });
        super.onCreate(savedInstanceState);
        Alerts.channels(this);
        askPermission = registerForActivityResult(new ActivityResultContracts.RequestPermission(), (granted) -> {
            prefs().edit().putBoolean("asked", true).apply();
            if (granted) TunnelService.refresh(this);
            answer();
        });
        // The composer's mic: asked at its first tap. Refused: the page says how to allow it.
        askMic = registerForActivityResult(new ActivityResultContracts.RequestPermission(), (granted) -> {
            getSharedPreferences("wisp.dictation", 0).edit().putBoolean("asked", true).apply();
            if (granted) dictation().start();
            else dictated("error", "", micBlocked() ? "blocked" : "denied");
        });
        // wisp's page is served from the machine (http://127.0.0.1:<port>), where Capacitor's bridge
        // isn't injected, and the WebView has no Notification API: web/js/features/notify.js
        // uses this instead.
        WebView web = getBridge().getWebView();
        web.addJavascriptInterface(new Notify(), "wispAndroid");
        // Take photo / Record video in the attach menu open the camera (Capture.java).
        web.setWebChromeClient(new Capture(getBridge()));
        // Between pages (the list, then wisp's) the WebView shows its own background: the pages'
        // (--bg in web/css/tokens.css), so dark mode doesn't flash white. It also draws the parts
        // just off screen ahead of time, so a fling doesn't show blank tiles.
        // The page's own theme (its last, kept by Bars) on the window, the bars and the WebView, now and once more after
        // Capacitor's SystemBars has set its own (posted, as that is): a dark wisp on a light phone had light grey bars.
        Bars.restore(this);
        web.post(() -> Bars.restore(this));
        web.getSettings().setOffscreenPreRaster(true);
        // Tapped with the app gone (closed, or killed while the screen was off): the intent comes
        // here, not to onNewIntent. Not on a re-create, which would open it again.
        if (savedInstanceState == null) {
            openTask = taskOf(getIntent());
            opened(getIntent());
            Shared.clear(this); // a share the app was killed holding
            receive(getIntent());
        }
        // wisp's page comes from the computer through the tunnel. SSH can be up while wisp isn't
        // (it was quit or crashed there), and with nothing cached the WebView would show its own
        // error page. Instead: back to the computers list, which says what's happening, while the
        // tunnel reconnects (that starts wisp again) and opens wisp once it answers.
        // One client for both: it extends Grid.Client so cloud computers (wisp Grid) load here too
        // instead of in the browser, where the page isn't the app's (no way back to the list).
        getBridge().setWebViewClient(new Grid.Client(getBridge(), this) {
            @Override
            public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
                super.onReceivedError(view, request, error);
                if (!request.isForMainFrame() || !request.getUrl().toString().startsWith("http://127.0.0.1:")) return;
                WispSshPlugin.nudgeTunnel();
                view.stopLoading();
                clearHistory = true;
                view.loadUrl(getBridge().getLocalUrl() + "/?reopen=1");
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                super.onPageFinished(view, url);
                if (clearHistory && url != null && url.startsWith(getBridge().getLocalUrl())) {
                    clearHistory = false;
                    view.clearHistory();
                }
                if (openTask != null && wispPage(url)) {
                    open(openTask);
                    openTask = null;
                }
                if (shared != null) {
                    offerShare();
                    if (wispPage(url)) view.postDelayed(MainActivity.this::stillShared, STILL_SHARED_MS);
                }
            }
        });
        // Back goes back in the WebView: from wisp's page to the machines list, and closes an open
        // sheet there (it pushes a history entry). Only with nothing to go back to does it leave.
        // Predictive Back (Android 14+, on by default from targetSdk 36): while the bundle takes Back, the gesture's
        // start, progress and cancel go to the page as `wisp-back` events, which draws the page going back under the
        // finger (ADR-0165); letting go is handleOnBackPressed, as for the button.
        getOnBackPressedDispatcher().addCallback(this, new OnBackPressedCallback(true) {
            @Override
            public void handleOnBackStarted(BackEventCompat e) {
                gesture("{phase:'start',edge:'" + edgeOf(e) + "'}");
            }

            @Override
            public void handleOnBackProgressed(BackEventCompat e) {
                gesture("{phase:'progress',edge:'" + edgeOf(e) + "',progress:" + Math.max(0f, Math.min(1f, e.getProgress())) + "}");
            }

            @Override
            public void handleOnBackCancelled() {
                gesture("{phase:'cancel'}");
            }

            @Override
            public void handleOnBackPressed() {
                if (WispSshPlugin.back()) return; // the bundle (v2) closes what's open, or calls leave
                WebView web = getBridge().getWebView();
                if (web.canGoBack()) {
                    web.goBack();
                    return;
                }
                setEnabled(false);
                getOnBackPressedDispatcher().onBackPressed();
                setEnabled(true);
            }
        });
    }

    private static String edgeOf(BackEventCompat e) {
        return e.getSwipeEdge() == BackEventCompat.EDGE_RIGHT ? "right" : "left";
    }

    /** A Back gesture event to the page (shell platform/capacitor.ts nativeBack), only while the bundle takes Back. */
    private void gesture(String detail) {
        if (!WispSshPlugin.takesBack()) return;
        WebView web = getBridge().getWebView();
        web.evaluateJavascript("window.dispatchEvent(new CustomEvent('wisp-back',{detail:" + detail + "}))", null);
    }

    // A rotation or the phone's dark mode: Capacitor's SystemBars puts the theme's window background back, and the page
    // says its colours again only if its theme changed.
    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        Bars.restore(this);
    }

    @Override
    public void onResume() {
        super.onResume();
        resumed = true;
    }

    @Override
    public void onPause() {
        resumed = false;
        // Leaving the app stops listening: the mic isn't kept open in the background.
        if (dictation != null && dictation.active()) {
            dictation.cancel();
            dictated("end", "", "");
        }
        super.onPause();
    }

    // Left for good (Back from wisp's page with nothing before it) on a cloud computer: its page is
    // gone with the WebView, so the service would only keep an empty app and its notification up.
    // An SSH tunnel stays, so coming back opens that computer at once.
    @Override
    public void onDestroy() {
        if (isFinishing() && !WispSshPlugin.hasTunnel()) TunnelService.stop(this);
        if (isFinishing()) Shared.clear(this); // nothing shared stays behind the app
        super.onDestroy();
    }

    // A tapped task notification: wisp's page reveals the task (its #/s/<id> route). On the list
    // (the tunnel is reconnecting after the screen was off, or no computer is open yet) it waits
    // for wisp's page to load instead of being dropped.
    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if (receive(intent) || opened(intent)) return;
        String task = taskOf(intent);
        if (task == null || getBridge() == null) return;
        if (wispPage(getBridge().getWebView().getUrl())) open(task);
        else openTask = task;
    }

    // v2: a notification the bundle posted (Notifications.schedule) goes back to the bundle.
    private static boolean opened(Intent intent) {
        String target = intent == null ? null : intent.getStringExtra(Alerts.EXTRA_TARGET);
        if (target == null) return false;
        WispSshPlugin.opened(target);
        return true;
    }

    private static String taskOf(Intent intent) {
        String task = intent == null ? null : intent.getStringExtra(Alerts.EXTRA_TASK);
        return task == null || task.isEmpty() ? null : task;
    }

    // From the share sheet (Shared.java): read now, while the grant lasts, and kept in memory and
    // the cache folder until wisp's page takes it. On the computers list the page says it's waiting
    // (mobile/www/app.js), and opening a computer delivers it.
    private boolean receive(Intent intent) {
        Shared s = Shared.from(this, intent);
        if (s == null) return false;
        Shared before = shared;
        shared = s;
        if (before != null) before.delete();
        new Thread(() -> {
            s.read(this);
            if (shared == s) offerShare();
            else s.delete(); // a newer one took its place while this one was read
        }, "wisp-share").start();
        return true;
    }

    // Tells the page there's a share. The page that may take it gets its token in the event, in the
    // main frame: the only way to it, since any frame can reach the bridge. Without one, the list
    // repaints its note. The page itself checks its origin too: the frame may have moved on since getUrl().
    private void offerShare() {
        runOnUiThread(() -> {
            Shared s = shared;
            String origin = s != null && s.ready ? takerOrigin(getBridge().getWebView().getUrl()) : null;
            JSONObject detail = new JSONObject();
            try {
                if (origin != null) detail.put("token", s.token.toString());
            } catch (org.json.JSONException ignored) {}
            String event = "window.dispatchEvent(new CustomEvent('wisp-share', { detail: " + detail + " }))";
            js(origin != null ? "if (location.origin === " + JSONObject.quote(origin) + ") " + event : event);
        });
    }

    // Who may take a share: wisp's page on the computer open now (v1's page), or the app's own page
    // (v2: the bundle from the APK, mobile/web share-in.ts), which keeps it unclaimed until a computer
    // can take tasks and says so itself. Anything else that loads here (a grid's sign-in) never is.
    private String takerOrigin(String url) {
        if (wispPage(url)) return WispSshPlugin.pageOrigin();
        String own = Shared.originOf(getBridge().getLocalUrl());
        return own != null && own.equals(Shared.originOf(url)) ? own : null;
    }

    // A computer's page on an older wisp has nothing to take it: say so, and keep it for another
    // computer. Only on that page (the app's own says why it waits), and never once it was taken.
    private static final long STILL_SHARED_MS = 20_000;
    private void stillShared() {
        if (shared == null || !shared.ready || !wispPage(getBridge().getWebView().getUrl())) return;
        Toast.makeText(this, "This computer’s wisp didn’t take what you shared: it may be too old. Update wisp there, or open another computer.", Toast.LENGTH_LONG).show();
    }

    // The computer the app has open, at its exact origin, and nothing else that can load here.
    private boolean wispPage(String url) {
        return Shared.isPage(url, WispSshPlugin.pageOrigin());
    }

    // wisp's page opens it without a history entry (window.wispOpen); an older wisp only has the route.
    private void open(String task) {
        js("window.wispOpen ? wispOpen(" + JSONObject.quote(task) + ") : (location.hash = " + JSONObject.quote("#/s/" + task) + ")");
    }

    private Dictation dictation() {
        if (dictation == null) dictation = new Dictation(this, (state, v) -> dictated(state, v[0], v[1]));
        return dictation;
    }

    private void dictated(String state, String text, String error) {
        JSONObject d = new JSONObject();
        try {
            d.put("state", state);
            d.put("text", text);
            d.put("error", error);
        } catch (org.json.JSONException ignored) {}
        js("window.dispatchEvent(new CustomEvent('wisp-dictation', { detail: " + d + " }))");
    }

    // Refused for good ("Don't ask again", or twice): only Android's settings can allow it now.
    private boolean micBlocked() {
        return getSharedPreferences("wisp.dictation", 0).getBoolean("asked", false) && !shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO);
    }

    private SharedPreferences prefs() {
        return getSharedPreferences("wisp.notify", 0);
    }

    private void answer() {
        js("window.dispatchEvent(new CustomEvent('wisp-notify-permission', { detail: " + JSONObject.quote(permission()) + " }))");
    }

    private void js(String code) {
        runOnUiThread(() -> getBridge().getWebView().evaluateJavascript(code, null));
    }

    // The Notification API's permission names. Android only asks twice; after that it's denied.
    private String permission() {
        boolean enabled = NotificationManagerCompat.from(this).areNotificationsEnabled();
        if (Build.VERSION.SDK_INT < 33) return enabled ? "granted" : "denied";
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) {
            return enabled ? "granted" : "denied";
        }
        boolean asked = prefs().getBoolean("asked", false);
        return asked && !shouldShowRequestPermissionRationale(Manifest.permission.POST_NOTIFICATIONS) ? "denied" : "default";
    }

    /** window.wispAndroid. Called on a WebView thread, so nothing here touches views directly. */
    /** fades the launch screen out over the drawn page (once; a later call does nothing) */
    private void dropSplash() {
        SplashScreenViewProvider p = splash;
        if (p == null) return;
        splash = null;
        // the icon goes at once and only the plain background fades: on Android 12+ the icon is its own layer, which
        // the view's alpha didn't fade, so a grey circle sat over the first screen until the end (R1-18)
        android.view.View icon = p.getIconView();
        if (icon != null) icon.setVisibility(android.view.View.INVISIBLE);
        p.getView().animate().alpha(0f).setDuration(150).withEndAction(p::remove).start();
    }

    private final class Notify {
        /** wisp's page has drawn its first screen: the launch screen goes once the WebView has that frame ready to show
         *  (its visual state callback), so the logo gives way to the screen, never to a blank WebView */
        @JavascriptInterface
        public void painted() {
            runOnUiThread(() -> getBridge().getWebView().postVisualStateCallback(0, new WebView.VisualStateCallback() {
                @Override
                public void onComplete(long requestId) {
                    painted = true;
                    dropSplash();
                }
            }));
        }

        @JavascriptInterface
        public String permission() {
            return MainActivity.this.permission();
        }

        @JavascriptInterface
        public void requestPermission() {
            if (Build.VERSION.SDK_INT < 33 || !"default".equals(permission())) {
                answer();
                return;
            }
            runOnUiThread(() -> askPermission.launch(Manifest.permission.POST_NOTIFICATIONS));
        }

        @JavascriptInterface
        public String tunnel() {
            return WispSshPlugin.pageState();
        }

        // The attach menu offers Take photo / Record video only to an app that has Capture.java.
        @JavascriptInterface
        public boolean camera() {
            return true;
        }

        // The composer's mic (web/js/features/dictate.js): only on a phone with a speech service.
        @JavascriptInterface
        public boolean dictation() {
            return Dictation.available(MainActivity.this);
        }

        @JavascriptInterface
        public void dictate() {
            runOnUiThread(() -> {
                if (ContextCompat.checkSelfPermission(MainActivity.this, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) MainActivity.this.dictation().start();
                else askMic.launch(Manifest.permission.RECORD_AUDIO);
            });
        }

        @JavascriptInterface
        public void dictateStop() {
            runOnUiThread(() -> {
                if (dictation != null) dictation.stop();
            });
        }

        // A field the page focused for you (New task's prompt, a sheet's first field): the WebView doesn't bring the
        // keyboard up for a focus a script made, so the page asks (R1-15). Nothing when it's up already.
        @JavascriptInterface
        public void keyboard() {
            runOnUiThread(() -> {
                WebView web = getBridge().getWebView();
                androidx.core.view.WindowInsetsCompat in = androidx.core.view.ViewCompat.getRootWindowInsets(web);
                if (in != null && in.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime())) return;
                web.requestFocus();
                androidx.core.view.WindowCompat.getInsetsController(getWindow(), web).show(androidx.core.view.WindowInsetsCompat.Type.ime());
            });
        }

        @JavascriptInterface
        public boolean foreground() {
            return resumed;
        }

        @JavascriptInterface
        public void notify(String id, String title, String body) {
            if (id == null || id.isEmpty()) return;
            Alerts.task(MainActivity.this, id, title == null ? "wisp" : title, body == null ? "" : body);
        }

        // Something shared to wisp (web/js/features/share-in.js, and the list's note in mobile/www).
        // Any frame gets here: this and askShare say nothing about what was shared, and the rest
        // answer only to the share's token (Shared.Token), which only the main frame is told.
        @JavascriptInterface
        public boolean hasShare() {
            return shared != null;
        }

        // The page at boot: the answer is the event, in the main frame, never a return value.
        @JavascriptInterface
        public void askShare() {
            offerShare();
        }

        @JavascriptInterface
        public String takeShare(String token) {
            Shared s = shared;
            if (s == null || !s.ready || !s.token.claim(token)) return "";
            shared = null;
            Shared before = taking; // still being read: its next piece comes back empty, and it says so
            taking = s;
            if (before != null) before.delete();
            return s.json();
        }

        @JavascriptInterface
        public String shareChunk(String token, int file, double offset) {
            Shared s = taking;
            return s == null || !s.token.holds(token) ? "" : s.chunk(file, (long) offset);
        }

        @JavascriptInterface
        public void shareDone(String token) {
            Shared s = taking;
            if (s == null || !s.token.holds(token)) return;
            taking = null;
            s.delete();
        }

        // Download (web/js/ui/image.js): the answer comes back as a `wisp-saved` event with this id.
        @JavascriptInterface
        public void save(String id, String url, String name) {
            Saves.save(MainActivity.this, url == null ? "" : url, name, (where, error) -> {
                JSONObject d = new JSONObject();
                try {
                    d.put("id", id);
                    d.put("where", where);
                    d.put("error", error);
                } catch (org.json.JSONException ignored) {}
                js("window.dispatchEvent(new CustomEvent('wisp-saved', { detail: " + d + " }))");
            });
        }

        // The saved toast's Open: the folder a save went to (Saves.open; only Pictures, Movies or Download/wisp).
        @JavascriptInterface
        public boolean openSaved(String where) {
            return Saves.open(MainActivity.this, where);
        }
    }
}
