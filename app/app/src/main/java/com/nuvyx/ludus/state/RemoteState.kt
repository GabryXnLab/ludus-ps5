package com.nuvyx.ludus.state

import com.nuvyx.ludus.proto.Event
import com.nuvyx.ludus.proto.EventKind
import com.nuvyx.ludus.proto.Line
import com.nuvyx.ludus.proto.SafetyReason

enum class Conn { DISCONNECTED, CONNECTING, CONNECTED }

/** Ultimo stop chiesto dall'app: tempi in ms dal tocco alla `Reply` e all'evento `safety/stop`. */
data class StopState(
    val id: ULong,
    val sentAtNanos: Long,
    val replyMs: Long? = null,
    val safetyMs: Long? = null,
    val error: String? = null,
    /** Nessuna `Reply` entro 1 s: l'app lo dice e ritenta. */
    val unconfirmed: Boolean = false,
)

data class UiState(
    val conn: Conn = Conn.DISCONNECTED,
    val status: com.nuvyx.ludus.proto.Status? = null,
    /** Dal più recente, al più [MAX_EVENTS]. */
    val events: List<Event> = emptyList(),
    val stop: StopState? = null,
    /** Avviso breve per il proprietario (es. «non connesso»). */
    val notice: String? = null,
)

const val MAX_EVENTS = 200

/** Riduttore puro: nessun I/O, l'ora arriva da fuori (test senza orologio né `.so`). */
object RemoteState {
    fun onConn(s: UiState, conn: Conn): UiState =
        s.copy(conn = conn, notice = if (conn == Conn.CONNECTED) null else s.notice)

    /** STOP toccato a socket chiuso: niente coda silenziosa. */
    fun onStopRefused(s: UiState): UiState = s.copy(notice = "non connesso: stop non inviato")

    fun onStopSent(s: UiState, id: ULong, nowNanos: Long): UiState =
        s.copy(stop = StopState(id, nowNanos), notice = null)

    /** Scaduto il secondo senza `Reply` per lo stop `id`. */
    fun onStopTimeout(s: UiState, id: ULong): UiState {
        val st = s.stop ?: return s
        if (st.id != id || st.replyMs != null) return s
        return s.copy(stop = st.copy(unconfirmed = true), notice = "stop non confermato: ritento")
    }

    fun reduce(s: UiState, line: Line, nowNanos: Long): UiState = when (line) {
        is Line.Reply -> {
            val r = line.reply
            var next = if (r.status != null) s.copy(status = r.status) else s
            val st = next.stop
            if (st != null && st.id == r.id && st.replyMs == null) {
                next = next.copy(
                    stop = st.copy(replyMs = ms(st.sentAtNanos, nowNanos), error = if (r.ok) null else r.error, unconfirmed = false),
                    notice = if (r.ok) null else "stop rifiutato: ${r.error}",
                )
            }
            next
        }
        is Line.Event -> onEvent(s, line.event, nowNanos)
        // owner_ask e righe fuori contratto: la v1 non le mostra.
        is Line.Other -> s
    }

    private fun onEvent(s: UiState, e: Event, nowNanos: Long): UiState {
        var next = s.copy(events = (listOf(e) + s.events).take(MAX_EVENTS))
        val st = next.stop
        when (val k = e.kind) {
            is EventKind.Safety ->
                if (k.reason == SafetyReason.STOP && st != null && st.safetyMs == null) {
                    next = next.copy(stop = st.copy(safetyMs = ms(st.sentAtNanos, nowNanos)))
                }
            is EventKind.Stream -> next.status?.let { next = next.copy(status = it.copy(stream = k.state)) }
            is EventKind.ScreenChanged -> next.status?.let { next = next.copy(status = it.copy(screen = k.screen)) }
            else -> {}
        }
        return next
    }

    /** Eventi dopo cui l'app richiede `status` (il resto dello stato non viaggia negli eventi). */
    fun wantsStatus(line: Line): Boolean = line is Line.Event && when (line.event.kind) {
        is EventKind.Notif, is EventKind.Stream, is EventKind.Safety -> true
        else -> false
    }

    private fun ms(from: Long, to: Long) = (to - from) / 1_000_000
}
