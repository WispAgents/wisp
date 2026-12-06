package dev.trywisp.mobile;

import android.app.Notification;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.IBinder;
import androidx.core.app.NotificationCompat;
import androidx.core.app.ServiceCompat;
import androidx.core.content.ContextCompat;

/**
 * Runs while the page watches a task on the computer it has open, or an SSH computer is held (Stay.decide), or v1's
 * list opened a cloud computer (WispSshPlugin.stayOpen).
 * Without it Android freezes the app a few seconds after it leaves the screen: the tunnel and
 * wisp's live stream drop, and the page can't post a notification when a task finishes or asks.
 * Its own notification (low importance, no sound) says what it holds, in words that are true (ADR-0178).
 */
public class TunnelService extends Service {
    private static final String EXTRA_TITLE = "title";
    private static final String EXTRA_TEXT = "text";
    private static final int ID = 1;
    private static volatile String running; // the notification's title while started
    private static final Object lock = new Object();
    private static int pending; // starts whose onStartCommand hasn't run yet
    private static boolean stopWhenStarted;

    private static volatile String runningText = "";

    /** v1's list (a cloud computer it opened, its own tunnel): *Connected to <name>*. */
    static void start(Context ctx, String name) {
        start(ctx, name == null || name.isEmpty() ? "Connected" : "Connected to " + name, Stay.HOLD_TEXT);
    }

    /**
     * Runs it with these words (Stay.decide). Already running: its notification changes in place, which works from the
     * background too (a second startForegroundService there is refused on Android 12+): a task ending while the app is
     * behind turns *Watching 2 tasks* into *Watching 1 task*.
     */
    static void start(Context ctx, String title, String text) {
        synchronized (lock) {
            if (running != null && pending == 0 && !stopWhenStarted) {
                running = title;
                runningText = text;
                try {
                    androidx.core.app.NotificationManagerCompat.from(ctx).notify(ID, note(ctx, title, text));
                } catch (SecurityException e) {
                    // notifications not allowed: the service runs on without its words
                }
                return;
            }
        }
        Intent i = new Intent(ctx, TunnelService.class).putExtra(EXTRA_TITLE, title).putExtra(EXTRA_TEXT, text);
        synchronized (lock) {
            try {
                ContextCompat.startForegroundService(ctx, i);
                pending++;
                stopWhenStarted = false;
            } catch (RuntimeException e) {
                // Not allowed from the background (a reconnect): the tunnel still works while open.
            }
        }
    }

    static void stop(Context ctx) {
        synchronized (lock) {
            running = null;
            // Stopped before onStartCommand called startForeground, Android kills the app ("did not
            // then call Service.startForeground()"): a quick Connect then Disconnect. Stop it there.
            if (pending > 0) {
                stopWhenStarted = true;
                return;
            }
        }
        ctx.stopService(new Intent(ctx, TunnelService.class));
    }

    /** Started, or on its way (a refused start clears it): restay starts it again when it isn't. */
    static boolean isRunning() {
        synchronized (lock) {
            return running != null || pending > 0;
        }
    }

    // Started before notifications were allowed, its notification was dropped: post it again.
    static void refresh(Context ctx) {
        String title = running;
        if (title != null) start(ctx, title, runningText);
    }

    private static Notification note(Context ctx, String title, String text) {
        Alerts.channels(ctx);
        return new NotificationCompat.Builder(ctx, Alerts.CONNECTION)
            .setSmallIcon(R.drawable.ic_stat_wisp)
            .setContentTitle(title)
            .setContentText(text)
            .setOngoing(true)
            .setShowWhen(false)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setContentIntent(Alerts.open(ctx, null))
            .build();
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String title = intent == null ? null : intent.getStringExtra(EXTRA_TITLE);
        String text = intent == null ? null : intent.getStringExtra(EXTRA_TEXT);
        if (title == null || title.isEmpty()) title = "Connected";
        if (text == null) text = "";
        Notification n = note(this, title, text);
        int type = Build.VERSION.SDK_INT >= 34 ? ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE : 0;
        boolean up;
        try {
            ServiceCompat.startForeground(this, ID, n, type);
            up = true;
        } catch (RuntimeException e) {
            // Refused (Android 12+ from the background, a missing permission): the tunnel still
            // works while the app is open, so don't crash, just don't keep the service.
            up = false;
        }
        // This start is done either way, so a Disconnect that came meanwhile is honoured here and a
        // refused start doesn't leave `pending` or `running` claiming a service that isn't there.
        synchronized (lock) {
            if (pending > 0) pending--;
            boolean stop = !up || (stopWhenStarted && pending == 0);
            if (pending == 0) stopWhenStarted = false;
            running = stop ? null : title;
            runningText = text;
            // Only this start: one still on its way (a reconnect) keeps the service.
            if (stop) stopSelf(startId);
        }
        return START_NOT_STICKY;
    }

    // Swiped away from recents: the page is gone, so nothing would show the alerts.
    @Override
    public void onTaskRemoved(Intent root) {
        WispSshPlugin.stopTunnel();
        running = null;
        stopSelf();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
