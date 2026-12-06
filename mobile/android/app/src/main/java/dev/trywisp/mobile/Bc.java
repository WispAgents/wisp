package dev.trywisp.mobile;

import java.security.Provider;
import java.security.Security;
import java.util.Map;
import net.schmizz.sshj.common.SecurityUtils;
import org.bouncycastle.jce.provider.BouncyCastleProvider;

/**
 * The full BouncyCastle, for SSH and the phone's keys: Android ships a cut-down "BC" without Ed25519, which sshj and
 * {@link Keys} need. It's registered beside Android's, under its own name ({@link #NAME}), and sshj is told to use it:
 * Android's "BC" is never taken out. (It was swapped for the full one, and the WebView's TLS checks read their BKS key
 * store from Android's: a check that ran in the swap's window failed with "BKS not found", and the process's HTTPS
 * stayed broken, every computer Offline.)
 *
 * <p>Building the provider's tables takes 0.3 s (release) to 2 s (debug) of CPU, so it isn't done at start (R1-06),
 * where it held up the page's load; a phone that only uses wisp Cloud never needs it. What makes, reads or uses keys
 * (WispSshPlugin.crypto) and every SSH session (Tunnel.once) calls {@link #ready()} first.
 */
final class Bc {
    /** The full BouncyCastle's name here: sshj and {@link Keys} ask for their algorithms by it. */
    static final String NAME = "WispBC";

    private static boolean done;

    private Bc() {}

    /** BouncyCastle's algorithms under {@link #NAME}: its table (each algorithm's class, its aliases and attributes),
     *  copied; JCA makes each one from its class, as it does for any provider listed by properties. */
    static final class Named extends Provider {
        private static final long serialVersionUID = 1L;

        Named(Provider full) {
            super(NAME, 1.0, "BouncyCastle for SSH, beside Android's own BC"); // Android has no (String, String, String) one
            for (Map.Entry<Object, Object> e : full.entrySet()) {
                String k = String.valueOf(e.getKey());
                // the provider's own description (Provider.id name / version / info) stays this one's
                if (k.startsWith("Provider.id")) continue;
                put(k, e.getValue());
            }
        }
    }

    static synchronized void ready() {
        if (done) return;
        Security.addProvider(new Named(new BouncyCastleProvider()));
        // sshj's algorithms from it by name, and never its own registration of a "BC" (it would find Android's)
        SecurityUtils.setRegisterBouncyCastle(false);
        SecurityUtils.setSecurityProvider(NAME);
        done = true;
    }
}
