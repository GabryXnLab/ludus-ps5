package com.nuvyx.ludus.pair

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PairingTest {
    @Test
    fun deepLinkFillsBothFields() {
        val p = Pairing.fromDeepLink("ludus://pair?url=ws%3A%2F%2F192.0.2.3%3A8787&token=ab%2Bc")
        assertEquals(Pairing("ws://192.0.2.3:8787", "ab+c"), p)
        assertEquals("ws://192.0.2.3:8787/ws?token=ab%2Bc", p!!.wsUrl())
        assertTrue(p.isValid())
    }

    @Test
    fun otherLinksAreNotPairings() {
        assertNull(Pairing.fromDeepLink("https://pair?url=ws://x&token=t"))
        assertNull(Pairing.fromDeepLink("ludus://pair?url=ws://x"))
        assertNull(Pairing.fromDeepLink("ludus://altro?url=ws://x&token=t"))
    }

    @Test
    fun onlyWebSocketUrlsWithAHostAndATokenAreValid() {
        assertFalse(Pairing("http://x:8787", "t").isValid())
        assertFalse(Pairing("ws://x:8787", " ").isValid())
        assertFalse(Pairing("ws://", "t").isValid())
        assertEquals("ws://x/ws?token=t", Pairing("ws://x/", "t").wsUrl())
    }
}
