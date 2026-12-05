package dev.trywisp.mobile;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

/** The page's background as the bars get it (R1-17): getComputedStyle's rgb() or a hex, always opaque. */
public class BarsTest {
    @Test
    public void readsComputedStyleColoursAsOpaque() {
        assertEquals(Integer.valueOf(0xFF111111), Bars.parse("rgb(17, 17, 17)"));
        assertEquals(Integer.valueOf(0xFFFFFFFF), Bars.parse("rgba(255, 255, 255, 0.5)"));
        assertEquals(Integer.valueOf(0xFF1C1B1F), Bars.parse("#1c1b1f"));
        assertEquals(Integer.valueOf(0xFF0A0B0C), Bars.parse("rgb(10 11 12)"));
    }

    @Test
    public void refusesAnythingElse() {
        assertNull(Bars.parse(null));
        assertNull(Bars.parse(""));
        assertNull(Bars.parse("transparent"));
        assertNull(Bars.parse("#fff"));
        assertNull(Bars.parse("color(srgb 1 1 1)"));
    }

    @Test
    public void savedColoursGiveWayWhenThePageFollowedThePhoneAndThePhoneFlipped() {
        // the page followed the phone (light by day), the phone went dark: the defaults until the page says
        assertFalse(Bars.stillHolds(false, false, true));
        assertFalse(Bars.stillHolds(true, true, false));
        // wisp set to dark on a light phone: the page's choice holds whichever way the phone goes
        assertTrue(Bars.stillHolds(true, false, true));
        assertTrue(Bars.stillHolds(true, false, false));
        // no flip
        assertTrue(Bars.stillHolds(false, false, false));
    }
}
