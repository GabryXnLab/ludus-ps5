package com.nuvyx.ludus.ui

import com.nuvyx.ludus.state.StopState
import org.junit.Assert.assertEquals
import org.junit.Test

class PresentationTest {
    @Test fun stopMs_vuoto_senza_stop() = assertEquals("", stopMsText(null))

    @Test fun stopMs_mostra_reply_e_safety() {
        assertEquals("reply 12 ms · safety …", stopMsText(StopState(1uL, 0, replyMs = 12)))
        assertEquals("reply 12 ms · safety 30 ms", stopMsText(StopState(1uL, 0, replyMs = 12, safetyMs = 30)))
    }
}
