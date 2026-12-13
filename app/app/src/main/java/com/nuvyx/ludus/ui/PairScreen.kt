package com.nuvyx.ludus.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.nuvyx.ludus.pair.Pairing

@Composable
fun PairScreen(
    url: String,
    token: String,
    onUrl: (String) -> Unit,
    onToken: (String) -> Unit,
    onSave: () -> Unit,
) {
    val valid = Pairing(url, token).isValid()
    Column(Modifier.fillMaxSize().padding(16.dp)) {
        BasicText("Abbinamento")
        BasicText("URL del gateway (ws://host:porta)", Modifier.padding(top = 12.dp))
        Field(url, onUrl, Modifier.testTag("pair-url"))
        BasicText("Token", Modifier.padding(top = 12.dp))
        Field(token, onToken, Modifier.testTag("pair-token"))
        Box(
            Modifier.padding(top = 16.dp).fillMaxWidth()
                .background(if (valid) Color(0xFF2E7D32) else Color.Gray)
                .then(if (valid) Modifier.clickable(onClick = onSave) else Modifier)
                .padding(16.dp)
                .testTag("pair-save"),
        ) { BasicText("Salva", style = androidx.compose.ui.text.TextStyle(color = Color.White)) }
    }
}

@Composable
private fun Field(value: String, onChange: (String) -> Unit, modifier: Modifier) {
    BasicTextField(
        value = value,
        onValueChange = onChange,
        singleLine = true,
        modifier = modifier.fillMaxWidth().background(Color(0xFFEEEEEE)).padding(12.dp),
    )
}
