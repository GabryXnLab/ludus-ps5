package com.nuvyx.ludus

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.lifecycle.lifecycleScope
import com.nuvyx.ludus.net.GatewayClient
import com.nuvyx.ludus.pair.Pairing
import com.nuvyx.ludus.pair.PairingStore
import com.nuvyx.ludus.ui.PairScreen
import com.nuvyx.ludus.ui.StatusScreen

class MainActivity : ComponentActivity() {
    private lateinit var client: GatewayClient
    private lateinit var store: PairingStore
    private var saved by mutableStateOf<Pairing?>(null)
    private var editing by mutableStateOf(false)
    private var url by mutableStateOf("")
    private var token by mutableStateOf("")

    @OptIn(ExperimentalComposeUiApi::class)
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        client = GatewayClient(lifecycleScope)
        store = PairingStore(this)
        saved = store.load()
        saved?.let { url = it.url; token = it.token }
        handleLink(intent)
        setContent {
            Box(Modifier.fillMaxSize().safeDrawingPadding().semantics { testTagsAsResourceId = true }) {
                if (saved == null || editing) {
                    PairScreen(url, token, { url = it }, { token = it }, ::savePairing)
                } else {
                    val ui by client.state.collectAsState()
                    StatusScreen(ui, client::pause, client::resume, client::stop) { editing = true }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleLink(intent)
    }

    override fun onStart() {
        super.onStart()
        saved?.let(client::start)
    }

    override fun onStop() {
        client.close()
        super.onStop()
    }

    /** Il link precompila soltanto: salva solo il tocco su «Salva». */
    private fun handleLink(i: Intent?) {
        val p = i?.dataString?.let(Pairing::fromDeepLink) ?: return
        url = p.url
        token = p.token
        editing = true
    }

    private fun savePairing() {
        val p = Pairing(url, token)
        if (!p.isValid()) return
        store.save(p)
        saved = p
        editing = false
        client.start(p)
    }
}
