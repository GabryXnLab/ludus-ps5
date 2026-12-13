package com.nuvyx.ludus.ui

import com.nuvyx.ludus.proto.Event
import com.nuvyx.ludus.state.StopState

/** Una riga di lista per un evento: tempo del demone e nome della variante (es. `12.3 Safety`). */
fun eventLine(e: Event): String = "%.1f %s".format(java.util.Locale.ROOT, e.t, e.kind::class.simpleName ?: "?")

/** Millisecondi dell'ultimo stop per il campo `stop-ms`; vuoto se non c'è stato uno stop. */
fun stopMsText(s: StopState?): String {
    s ?: return ""
    val reply = s.replyMs?.let { "reply $it ms" } ?: "reply …"
    val safety = s.safetyMs?.let { "safety $it ms" } ?: "safety …"
    return "$reply · $safety"
}
