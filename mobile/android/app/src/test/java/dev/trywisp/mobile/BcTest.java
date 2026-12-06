package dev.trywisp.mobile;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertSame;

import java.security.KeyFactory;
import java.security.KeyPair;
import java.security.KeyPairGenerator;
import java.security.Provider;
import java.security.Security;
import java.security.Signature;
import javax.crypto.Cipher;
import javax.crypto.KeyAgreement;
import javax.crypto.Mac;
import net.schmizz.sshj.common.SecurityUtils;
import org.junit.Test;

// R1-06: the full BouncyCastle is put in off the UI thread; whoever needs it first waits for it.
// R2 (item 6): it goes in beside the platform's "BC" under its own name, never swapped for it: Android's serves the
// WebView's TLS checks their BKS key store, and a check in the swap's window broke the process's HTTPS.
public class BcTest {
    /** Android's cut-down "BC" stand-in: a provider of that name with nothing the SSH side needs. */
    static final class PlatformBc extends Provider {
        private static final long serialVersionUID = 1L;

        PlatformBc() {
            super("BC", 1.0, "the platform's own");
        }
    }

    @Test
    public void ready_leaves_the_platforms_bc_where_it_is_and_adds_its_own_once() throws Exception {
        Provider platform = Security.getProvider("BC");
        boolean stub = platform == null;
        if (stub) {
            platform = new PlatformBc();
            Security.insertProviderAt(platform, 1);
        }
        try {
            int at = java.util.Arrays.asList(Security.getProviders()).indexOf(platform);
            Bc.ready();
            Bc.ready(); // a second caller changes nothing
            assertSame("the platform's BC is never taken out", platform, Security.getProvider("BC"));
            assertEquals("nor moved", at, java.util.Arrays.asList(Security.getProviders()).indexOf(platform));
            assertEquals(1, java.util.Arrays.stream(Security.getProviders()).filter((p) -> p.getName().equals(Bc.NAME)).count());
            assertEquals("sshj asks the full one by name", Bc.NAME, SecurityUtils.getSecurityProvider());
        } finally {
            // The stub is this test's alone: the classes share one JVM, and MINA (FakeSshd, the computer's side) takes
            // any provider named "BC" for the real one and finds no key exchange in it. CI's class order ran BcTest
            // first: KeysTest and TunnelTest failed with "KeyExchangeFactories not set".
            if (stub) Security.removeProvider("BC");
        }
    }

    @Test
    public void the_ssh_side_finds_every_algorithm_it_uses_under_its_name() throws Exception {
        Bc.ready();
        KeyPair kp = KeyPairGenerator.getInstance("Ed25519", Bc.NAME).generateKeyPair();
        assertNotNull(KeyFactory.getInstance("Ed25519", Bc.NAME));
        Signature s = SecurityUtils.getSignature("Ed25519");
        s.initSign(kp.getPrivate());
        s.update(new byte[] {1, 2, 3});
        Signature v = Signature.getInstance("Ed25519", Bc.NAME);
        v.initVerify(kp.getPublic());
        v.update(new byte[] {1, 2, 3});
        assertEquals(true, v.verify(s.sign()));
        // the key exchange, the ciphers and MACs sshj's default config offers
        assertNotNull(SecurityUtils.getKeyAgreement("X25519"));
        assertNotNull(SecurityUtils.getKeyAgreement("ECDH"));
        assertNotNull(SecurityUtils.getKeyPairGenerator("EC"));
        assertNotNull(SecurityUtils.getCipher("AES/CTR/NoPadding"));
        assertNotNull(SecurityUtils.getCipher("AES/GCM/NoPadding"));
        assertNotNull(SecurityUtils.getMAC("HmacSHA256"));
        assertNotNull(SecurityUtils.getMessageDigest("SHA-256"));
        assertNotNull(SecurityUtils.getSignature("SHA256withRSA"));
        assertNotNull(SecurityUtils.getSignature("SHA256withECDSA"));
        assertNotNull(Cipher.getInstance("ChaCha20", Bc.NAME));
        assertNotNull(Mac.getInstance("HmacSHA512", Bc.NAME));
        assertNotNull(KeyAgreement.getInstance("X25519", Bc.NAME));
    }

    @Test
    public void callers_on_many_threads_all_find_it_ready() throws Exception {
        Thread[] ts = new Thread[8];
        Throwable[] failed = new Throwable[1];
        for (int i = 0; i < ts.length; i++) {
            ts[i] = new Thread(() -> {
                try {
                    Bc.ready();
                    KeyPairGenerator.getInstance("Ed25519", Bc.NAME);
                } catch (Throwable e) {
                    failed[0] = e;
                }
            });
            ts[i].start();
        }
        for (Thread t : ts) t.join();
        if (failed[0] != null) throw new AssertionError(failed[0]);
    }
}
