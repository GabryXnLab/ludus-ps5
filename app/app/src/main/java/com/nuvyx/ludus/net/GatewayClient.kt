package com.nuvyx.ludus.net

import android.os.SystemClock
import android.util.Log
import com.nuvyx.ludus.pair.Pairing
import com.nuvyx.ludus.proto.Command
import com.nuvyx.ludus.proto.encodeRequest
import com.nuvyx.ludus.proto.parseLine
import com.nuvyx.ludus.state.Conn
import com.nuvyx.ludus.state.RemoteState
import com.nuvyx.ludus.state.UiState
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong

/**
 * WebSocket verso ludus-gateway, aperto finché l'app è in primo piano ([start]/[close]).
 * Riconnessione con attesa crescente; `status` all'apertura, ogni 5 s e dopo notif/stream/safety.
 */
class GatewayClient(private val scope: CoroutineScope) {
    private val http = OkHttpClient.Builder().pingInterval(10, TimeUnit.SECONDS).build()
    private val ids = AtomicLong(1)
    private val _state = MutableStateFlow(UiState())
    val state: StateFlow<UiState> = _state

    @Volatile private var ws: WebSocket? = null
    private var loop: Job? = null

    fun start(p: Pairing) {
        close()
        loop = scope.launch {
            var backoffMs = 1_000L
            while (isActive) {
                val closed = kotlinx.coroutines.CompletableDeferred<Unit>()
                _state.update { RemoteState.onConn(it, Conn.CONNECTING) }
                ws = http.newWebSocket(Request.Builder().url(p.wsUrl()).build(), Listener(closed) { backoffMs = 1_000L })
                val ticker = launch { while (isActive) { delay(5_000); send(Command.Status) } }
                closed.await()
                ticker.cancel()
                ws = null
                _state.update { RemoteState.onConn(it, Conn.DISCONNECTED) }
                delay(backoffMs)
                backoffMs = (backoffMs * 2).coerceAtMost(30_000L)
            }
        }
    }

    fun close() {
        loop?.cancel(); loop = null
        ws?.close(1000, null); ws = null
        _state.update { RemoteState.onConn(it, Conn.DISCONNECTED) }
    }

    fun pause() = send(Command.Pause)
    fun resume() = send(Command.Resume)

    /** Solo su socket aperto; senza `Reply` entro 1 s lo dice e ritenta (stesso tocco, id nuovo). */
    fun stop() {
        val t0 = SystemClock.elapsedRealtimeNanos()
        scope.launch {
            repeat(STOP_ATTEMPTS) {
                val id = send(Command.Stop)
                if (id == null) { _state.update(RemoteState::onStopRefused); return@launch }
                // Il tempo misurato parte dal tocco, non dal ritentativo.
                _state.update { RemoteState.onStopSent(it, id, t0) }
                delay(1_000)
                _state.update { RemoteState.onStopTimeout(it, id) }
                if (_state.value.stop?.replyMs != null) return@launch
            }
        }
    }

    /** Id della richiesta, o null se il socket non è aperto. */
    private fun send(cmd: Command): ULong? {
        val sock = ws ?: return null
        if (_state.value.conn != Conn.CONNECTED) return null
        val id = ids.getAndIncrement().toULong()
        return if (sock.send(encodeRequest(id, cmd))) id else null
    }

    private inner class Listener(
        private val closed: kotlinx.coroutines.CompletableDeferred<Unit>,
        private val onOpen: () -> Unit,
    ) : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) {
            onOpen()
            _state.update { RemoteState.onConn(it, Conn.CONNECTED) }
            send(Command.Status)
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            val now = SystemClock.elapsedRealtimeNanos()
            val line = parseLine(text)
            val before = _state.value.stop
            _state.update { RemoteState.reduce(it, line, now) }
            logStop(before, _state.value.stop)
            if (RemoteState.wantsStatus(line)) send(Command.Status)
        }

        override fun onClosed(webSocket: WebSocket, code: Int, reason: String) { closed.complete(Unit) }
        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) { closed.complete(Unit) }
    }

    /** Contratto eventi della skill pc-emulator: `OHOSEV {json}` nel messaggio di logcat (non nel tag: pc-app cerca «OHOSEV {»), solo numeri. */
    private fun logStop(before: com.nuvyx.ludus.state.StopState?, after: com.nuvyx.ludus.state.StopState?) {
        if (after == null) return
        if (before?.replyMs == null && after.replyMs != null) Log.i("ludus", "OHOSEV {\"ev\":\"stop.reply\",\"ms\":${after.replyMs}}")
        if (before?.safetyMs == null && after.safetyMs != null) Log.i("ludus", "OHOSEV {\"ev\":\"stop.safety\",\"ms\":${after.safetyMs}}")
    }

    private companion object { const val STOP_ATTEMPTS = 3 }
}
