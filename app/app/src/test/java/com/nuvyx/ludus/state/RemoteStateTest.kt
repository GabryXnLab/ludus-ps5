package com.nuvyx.ludus.state

import com.nuvyx.ludus.proto.ConsoleState
import com.nuvyx.ludus.proto.Event
import com.nuvyx.ludus.proto.EventKind
import com.nuvyx.ludus.proto.Line
import com.nuvyx.ludus.proto.Reply
import com.nuvyx.ludus.proto.SafetyReason
import com.nuvyx.ludus.proto.Status
import com.nuvyx.ludus.proto.StreamState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RemoteStateTest {
    private fun reply(id: Long, ok: Boolean = true, status: Status? = null, error: String? = null) =
        Line.Reply(Reply(id.toULong(), ok, status, null, null, error))

    private fun event(kind: EventKind) = Line.Event(Event(1.0, false, kind))

    private fun status(stream: StreamState = StreamState.UP) =
        Status("0.1.0", 10.0, ConsoleState.READY, stream, "ps5.home", null, null, false, null, null, null, null)

    private val connected = RemoteState.onConn(UiState(), Conn.CONNECTED)

    @Test
    fun stopMeasuresReplyAndSafetyFromTheTouch() {
        var s = RemoteState.onStopSent(connected, 5u, nowNanos = 1_000_000_000)
        s = RemoteState.reduce(s, reply(5), nowNanos = 1_120_000_000)
        s = RemoteState.reduce(s, event(EventKind.Safety(SafetyReason.STOP, null)), nowNanos = 1_090_000_000)
        assertEquals(120L, s.stop!!.replyMs)
        assertEquals(90L, s.stop!!.safetyMs)
        assertNull(s.stop!!.error)
        assertFalse(s.stop!!.unconfirmed)
    }

    @Test
    fun replyToAnotherIdDoesNotConfirmTheStop() {
        var s = RemoteState.onStopSent(connected, 5u, 0)
        s = RemoteState.reduce(s, reply(4), 50_000_000)
        assertNull(s.stop!!.replyMs)
        s = RemoteState.onStopTimeout(s, 5u)
        assertTrue(s.stop!!.unconfirmed)
        assertEquals("stop non confermato: ritento", s.notice)
    }

    @Test
    fun timeoutAfterTheReplyChangesNothing() {
        var s = RemoteState.onStopSent(connected, 5u, 0)
        s = RemoteState.reduce(s, reply(5), 10_000_000)
        assertEquals(s, RemoteState.onStopTimeout(s, 5u))
    }

    @Test
    fun refusedStopIsReported() {
        var s = RemoteState.onStopSent(connected, 2u, 0)
        s = RemoteState.reduce(s, reply(2, ok = false, error = "boom"), 1_000_000)
        assertEquals("boom", s.stop!!.error)
        assertEquals("stop rifiutato: boom", s.notice)
    }

    @Test
    fun stopWithClosedSocketSaysNotConnected() {
        val s = RemoteState.onStopRefused(UiState())
        assertNull(s.stop)
        assertEquals("non connesso: stop non inviato", s.notice)
    }

    @Test
    fun statusFromReplyAndStreamEventsUpdateTheView() {
        var s = RemoteState.reduce(connected, reply(1, status = status()), 0)
        assertEquals("ps5.home", s.status!!.screen)
        s = RemoteState.reduce(s, event(EventKind.Stream(StreamState.DOWN)), 0)
        assertEquals(StreamState.DOWN, s.status!!.stream)
        s = RemoteState.reduce(s, event(EventKind.ScreenChanged("ps5.settings", 0.9, "ps5.home")), 0)
        assertEquals("ps5.settings", s.status!!.screen)
    }

    @Test
    fun eventsAreCappedNewestFirst() {
        var s = connected
        repeat(MAX_EVENTS + 5) { s = RemoteState.reduce(s, event(EventKind.Notif("n$it")), 0) }
        assertEquals(MAX_EVENTS, s.events.size)
        assertEquals(EventKind.Notif("n${MAX_EVENTS + 4}"), s.events.first().kind)
    }

    @Test
    fun linesOutsideTheContractAreIgnored() {
        val other = Line.Other("owner_ask", """{"type":"owner_ask"}""")
        assertEquals(connected, RemoteState.reduce(connected, other, 0))
        assertFalse(RemoteState.wantsStatus(other))
        assertTrue(RemoteState.wantsStatus(event(EventKind.Notif("x"))))
    }
}
