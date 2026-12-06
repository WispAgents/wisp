package dev.trywisp.mobile;

import java.security.Security;
import org.bouncycastle.jce.provider.BouncyCastleProvider;

/**
 * The full BouncyCastle provider, first: Android ships a cut-down "BC" without Ed25519, which sshj and
 * {@link Keys} need. Building the provider's tables takes 0.3 s (release) to 2 s (debug) of CPU, so it isn't
 * done at start (R1-06), where it held up the page's load; a phone that only uses wisp Cloud never needs it. What
 * makes, reads or uses keys (WispSshPlugin.crypto) and every SSH session (Tunnel.once) calls {@link #ready()} first.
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
