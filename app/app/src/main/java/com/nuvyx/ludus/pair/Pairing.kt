package com.nuvyx.ludus.pair

import android.content.Context
import java.net.URI
import java.net.URLDecoder
import java.net.URLEncoder

/** Indirizzo del gateway (`ws://host:porta`) e token del telefono (`ludus-gateway token add`). */
data class Pairing(val url: String, val token: String) {
    /** Endpoint reale del gateway: `GET /ws?token=…` (ludus-gateway/src/lib.rs). */
    fun wsUrl(): String = url.trimEnd('/') + "/ws?token=" + URLEncoder.encode(token, "UTF-8")

    fun isValid(): Boolean =
        token.isNotBlank() && runCatching { URI(url) }.getOrNull()?.let { u ->
            (u.scheme == "ws" || u.scheme == "wss") && !u.host.isNullOrEmpty()
        } == true

    companion object {
        /** `ludus://pair?url=…&token=…` → campi da confermare con «Salva»; null se non è un link di abbinamento. */
        fun fromDeepLink(link: String): Pairing? {
            val u = runCatching { URI(link) }.getOrNull() ?: return null
            if (u.scheme != "ludus" || u.host != "pair") return null
            val q = (u.rawQuery ?: return null).split('&').mapNotNull {
                val i = it.indexOf('=')
                if (i <= 0) null else it.substring(0, i) to URLDecoder.decode(it.substring(i + 1), "UTF-8")
            }.toMap()
            return Pairing(q["url"] ?: return null, q["token"] ?: return null)
        }
    }
}

/** SharedPreferences private (allowBackup=false nel manifest): il token non esce dal telefono. */
class PairingStore(context: Context) {
    private val prefs = context.getSharedPreferences("pairing", Context.MODE_PRIVATE)

    fun load(): Pairing? {
        val url = prefs.getString("url", null) ?: return null
        val token = prefs.getString("token", null) ?: return null
        return Pairing(url, token)
    }

    fun save(p: Pairing) = prefs.edit().putString("url", p.url).putString("token", p.token).apply()
}
