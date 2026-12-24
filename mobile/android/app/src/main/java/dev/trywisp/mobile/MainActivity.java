package dev.trywisp.mobile;

import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Bundle;
import androidx.core.content.ContextCompat;
import dev.rune.RuneActivity;
import java.util.HashMap;
import java.util.Map;
import java.util.function.BiConsumer;
import java.util.function.Consumer;

/**
 * wisp's one screen: the native app (apps/native) drawn by Rune's own view. What Android hands an app comes in here and
 * goes to it as events: a link, a note that was pressed, something shared from another app.
 */
public class MainActivity extends RuneActivity {
    // Rune keeps 0x5260 and on for its own pickers
    private static final int FIRST = 0x7000;
    private int next = FIRST;
    private final Map<Integer, BiConsumer<Integer, Intent>> results = new HashMap<>();
    private final Map<Integer, Consumer<Boolean>> answers = new HashMap<>();

    @Override
    protected void onCreate(Bundle was) {
        Phone.start(this); // the app asks for its computers as its view is made
        super.onCreate(was);
        if (was == null) {
            Shared.clear(this); // whatever an earlier run left
            take(getIntent());
        }
    }

    @Override
    protected String nativeLibraryName() {
        return Phone.LIBRARY;
    }

    @Override
    protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        setIntent(i);
        take(i);
    }

    // both are said here, as the iPhone's app says them, not by Rune's own way
    @Override
    protected boolean dispatchViewIntent(Intent i) {
        return false;
    }

    @Override
    protected boolean dispatchShareIntent(Intent i) {
        return false;
    }

    private void take(Intent i) {
        // opened again from Recents, Android replays the old one
        if (i == null || (i.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return;
        String target = i.getStringExtra(Alerts.EXTRA_TARGET);
        if (target != null) {
            Phone.tell("open", new JSObject().put("target", target));
        } else if (Intent.ACTION_VIEW.equals(i.getAction()) && i.getData() != null) {
            Phone.tell("url", new JSObject().put("url", i.getData().toString()));
        } else {
            Shared s = Shared.from(this, i);
            // 20 MB doesn't belong on the thread that draws; the grant to read it ends with this screen
            if (s != null) new Thread(() -> Phone.tell("shared", s.read(this)), "wisp-share").start();
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        Phone.front(true);
    }

    @Override
    protected void onPause() {
        Phone.front(false);
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        Phone.gone(this);
    }

    /** Opens another app's screen and hears how it ended. */
    void startFor(Intent i, BiConsumer<Integer, Intent> then) {
        int code = next++;
        startActivityForResult(i, code);
        results.put(code, then);
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        BiConsumer<Integer, Intent> then = results.remove(code);
        if (then != null) then.accept(result, data);
        else super.onActivityResult(code, result, data);
    }

    /** May it? Android asks when it hasn't yet, and stops asking after two noes. */
    void askFor(String permission, Consumer<Boolean> then) {
        if (ContextCompat.checkSelfPermission(this, permission) == PackageManager.PERMISSION_GRANTED) {
            then.accept(true);
            return;
        }
        int code = next++;
        answers.put(code, then);
        requestPermissions(new String[] {permission}, code);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] said) {
        Consumer<Boolean> then = answers.remove(code);
        if (then != null) then.accept(said.length > 0 && said[0] == PackageManager.PERMISSION_GRANTED);
        else super.onRequestPermissionsResult(code, names, said);
    }
}
