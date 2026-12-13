package com.nuvyx.ludus.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import com.nuvyx.ludus.state.UiState

@Composable
fun StatusScreen(
    ui: UiState,
    onPause: () -> Unit,
    onResume: () -> Unit,
    onStop: () -> Unit,
    onEditPairing: () -> Unit,
) {
    val s = ui.status
    Column(Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        BasicText("Connessione: ${ui.conn}", Modifier.testTag("conn"))
        if (s != null) {
            BasicText("Console: ${s.console} · stream: ${s.stream}")
            BasicText("Schermata: ${s.screen ?: "-"} · paused: ${s.paused}")
            BasicText("Goal: ${s.goal ?: "-"}")
        }
        ui.notice?.let { BasicText(it, style = TextStyle(color = Color(0xFFB71C1C))) }
        BasicText(stopMsText(ui.stop), Modifier.testTag("stop-ms"))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button("Pausa", Modifier.testTag("pause").weight(1f), onPause)
            Button("Riprendi", Modifier.testTag("resume").weight(1f), onResume)
            Button("Abbina", Modifier.weight(1f), onEditPairing)
        }
        Box(
            Modifier.fillMaxWidth().height(120.dp).background(Color(0xFFC62828))
                .clickable(onClick = onStop).testTag("stop"),
            contentAlignment = Alignment.Center,
        ) { BasicText("STOP", style = TextStyle(color = Color.White)) }
        LazyColumn(Modifier.weight(1f)) { items(ui.events) { BasicText(eventLine(it)) } }
    }
}

@Composable
private fun Button(label: String, modifier: Modifier, onClick: () -> Unit) {
    Box(modifier.background(Color(0xFFDDDDDD)).clickable(onClick = onClick).padding(12.dp), contentAlignment = Alignment.Center) {
        BasicText(label)
    }
}
