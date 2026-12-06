package dev.trywisp.mobile;

import android.app.Activity;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.view.Window;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsControllerCompat;

/**
 * The system bars and the window behind the page follow the page's theme (R1-17): wisp's own light / dark setting can
 * differ from the phone's, and where the WebView doesn't draw under the bars (a WebView before 140, the cutout side in
 * landscape) the window's background showed there, light grey in a dark app. The page says its background and whether
 * it's dark (WispSshPlugin.systemBars); it is kept, so the next start paints the bars right before the page loads, and
 * a resume or rotation never flashes another colour (R1-13).
 */
final class Bars {
    private static final String PREFS = "wisp.bars";

    private Bars() {}

    /** The page's background (0xAARRGGBB) and whether its theme is dark, on the window, the WebView and the bars' icons. */
    static void apply(Activity a, int color, boolean dark, boolean keep) {
        // R3-03: a scrim's dimmed colour (R2-19) only tints what shows behind the bars (the decor view's background): the
        // window background, the WebView's and the bars' icon appearance all re-dispatch the window insets, and the
        // WebView (inset by SystemBars) lost its margins for a frame, so every sheet opened with a jump. Never kept: the
        // next start paints the page's own. Coming back from a scrim to the colours already painted tints again.
        if (tintOnly(keep, paintedColor, paintedDark, color, dark)) {
            tint(a, color);
            return;
        }
        a.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putInt("color", color).putBoolean("dark", dark).putBoolean("night", night(a)).apply();
        paint(a, color, dark);
    }

    /** The last colours {@link #paint} put up (the window's, the WebView's and the icons'). */
    private static Integer paintedColor;
    private static boolean paintedDark;

    /**
     * Whether only the tint behind the bars changes: a scrim's colours (not kept), or the page's own colours coming back
     * after one, already what {@link #paint} last put up ({@code paintedColor}, null before the first paint).
     */
    static boolean tintOnly(boolean keep, Integer paintedColor, boolean paintedDark, int color, boolean dark) {
        return !keep || (paintedColor != null && paintedColor == color && paintedDark == dark);
    }

    private static void tint(Activity a, int color) {
        a.getWindow().getDecorView().setBackgroundColor(color);
    }

    private static boolean night(Activity a) {
        return (a.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
    }

    /**
     * Whether the saved colours still hold now the phone is in {@code night}: they don't when the page followed the
     * phone (it was dark exactly when the phone was) and the phone has flipped since; the page says its new colours only
     * once the WebView has the new mode, seconds later, with dark icons on a dark page until then.
     */
    static boolean stillHolds(boolean savedDark, boolean savedNight, boolean night) {
        return savedNight == night || savedDark != savedNight;
    }

    /** The last colours the page said, else the phone's own light or dark. UI thread. */
    static void restore(Activity a) {
        SharedPreferences p = a.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
        boolean night = night(a);
        boolean dark = p.getBoolean("dark", night);
        if (!p.contains("color") || !stillHolds(dark, p.getBoolean("night", dark), night)) {
            paint(a, night ? 0xFF111111 : 0xFFFFFFFF, night);
            return;
        }
        paint(a, p.getInt("color", 0xFFFFFFFF), dark);
    }

    private static void paint(Activity a, int color, boolean dark) {
        paintedColor = color;
        paintedDark = dark;
        Window w = a.getWindow();
        w.getDecorView().setBackgroundColor(color);
        w.setBackgroundDrawable(new android.graphics.drawable.ColorDrawable(color));
        WindowInsetsControllerCompat c = WindowCompat.getInsetsController(w, w.getDecorView());
        c.setAppearanceLightStatusBars(!dark);
        c.setAppearanceLightNavigationBars(!dark);
        // R4-04: the WebView itself is see-through, so what shows where it has no frame yet (the strip a closing keyboard
        // leaves until the page has laid out at the new height) is the decor view's colour: the page's, or a scrim's tint
        // while a sheet or dialog is up (tint), never a white band. Set once here: changing it re-dispatches the insets.
        if (a instanceof MainActivity m && m.getBridge() != null && m.getBridge().getWebView() != null) m.getBridge().getWebView().setBackgroundColor(webViewBackground());
    }

    /** The WebView's own background: none, the decor view's colour shows through it (R4-04). */
    static int webViewBackground() {
        return 0x00000000;
    }

    /** `#rrggbb` or `rgb(r, g, b)` (getComputedStyle's), opaque; null when it's neither. */
    static Integer parse(String css) {
        if (css == null) return null;
        String s = css.trim();
        try {
            if (s.matches("#[0-9a-fA-F]{6}")) return 0xFF000000 | Integer.parseInt(s.substring(1), 16);
            java.util.regex.Matcher m = java.util.regex.Pattern.compile("rgba?\\(\\s*(\\d+)[ ,]+(\\d+)[ ,]+(\\d+)").matcher(s);
            if (m.lookingAt()) {
                int r = Math.min(255, Integer.parseInt(m.group(1)));
                int g = Math.min(255, Integer.parseInt(m.group(2)));
                int b = Math.min(255, Integer.parseInt(m.group(3)));
                return 0xFF000000 | (r << 16) | (g << 8) | b;
            }
        } catch (NumberFormatException e) {
            return null;
        }
        return null;
    }
}
