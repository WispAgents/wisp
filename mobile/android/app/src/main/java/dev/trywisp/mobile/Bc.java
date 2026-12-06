package dev.trywisp.mobile;

import java.security.Security;
import org.bouncycastle.jce.provider.BouncyCastleProvider;

/**
 * The full BouncyCastle provider, first: Android ships a cut-down "BC" without Ed25519, which sshj and
 * {@link Keys} need. Building the provider's tables takes 0.3 s (release) to 2 s (debug) of CPU, so it isn't
 * done on the UI thread at start (R1-06): {@link WispSshPlugin#load} starts it on its vault thread, and
 * everything that makes keys or SSH sessions calls {@link #ready()} first, which waits for it or does it.
 */
final class Bc {
    private static boolean done;

    private Bc() {}

    static synchronized void ready() {
        if (done) return;
        // Built before Android's "BC" is taken out, and swapped back to back: that one serves the BKS key store the
        // WebView's TLS checks read (NetworkSecurityTrustManager), so a check that ran while it was gone failed with
        // "BKS not found" and the process's HTTPS stayed broken (every computer Offline).
        BouncyCastleProvider full = new BouncyCastleProvider();
        Security.removeProvider("BC");
        Security.insertProviderAt(full, 1);
        done = true;
    }
}
