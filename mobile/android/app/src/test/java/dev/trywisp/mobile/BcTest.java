package dev.trywisp.mobile;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;

import java.security.KeyPairGenerator;
import java.security.Security;
import org.junit.Test;

// R1-06: the full BouncyCastle provider is put in off the UI thread; whoever needs it first waits for it.
public class BcTest {
    @Test
    public void ready_puts_the_full_provider_first_once_and_ed25519_works() throws Exception {
        Bc.ready();
        Bc.ready(); // a second caller changes nothing
        assertEquals("BC", Security.getProviders()[0].getName());
        assertEquals(1, java.util.Arrays.stream(Security.getProviders()).filter((p) -> p.getName().equals("BC")).count());
        assertNotNull(KeyPairGenerator.getInstance("Ed25519", "BC").generateKeyPair());
    }

    @Test
    public void callers_on_many_threads_all_find_it_ready() throws Exception {
        Thread[] ts = new Thread[8];
        Throwable[] failed = new Throwable[1];
        for (int i = 0; i < ts.length; i++) {
            ts[i] = new Thread(() -> {
                try {
                    Bc.ready();
                    KeyPairGenerator.getInstance("Ed25519", "BC");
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
