package io.github.mrx31415.alcova.phone

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Looking
import io.github.mrx31415.alcova.core.can
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Tight
import io.github.mrx31415.alcova.shared.rememberPairing
import io.github.mrx31415.alcova.shared.rememberServers

@Composable fun Logo() = Row(Modifier, Arrangement.spacedBy(10.dp), Alignment.CenterVertically) { Image(painterResource(io.github.mrx31415.alcova.shared.R.drawable.arch), null, Modifier.size(34.dp), colorFilter = ColorFilter.tint(Ink.accent)); Text("Alcova", style = Tight.copy(letterSpacing = 0.em), fontSize = 29.sp) }

/** Lists the servers at home. Typing an address is for when there is none, or it is elsewhere. */
@Composable fun AddressPage(before: String, problem: String?, connect: (String) -> Unit) {
    var typing by rememberSaveable { mutableStateOf(problem != null) }; var typed by rememberSaveable { mutableStateOf(before) }
    val s = rememberServers()
    BackHandler(typing) { typing = false }
    Middle {
        Logo()
        if (typing) {
            Heading("Where is your Alcova?"); Dim("The address you open it at in a browser, such as 192.0.2.5:8600")
            Field(typed, { typed = it }, "Address", { connect(typed) }, type = KeyboardType.Uri, action = ImeAction.Go)
            if (problem != null) Text("$problem.", color = Ink.bad)
            Press("Connect", { connect(typed) }, strong = true)
        } else {
            Heading(when { s.found.size > 1 -> "Which Alcova is yours?"; s.found.size == 1 -> "Is this your Alcova?"; s.looking -> "Looking for your Alcova…"; else -> "No Alcova found" })
            Dim(if (s.found.isEmpty() && !s.looking) "Is it running, and is this phone on the same Wi-Fi? You can also type its address." else "On the network this phone is on")
            for (f in s.found) key(f.at) { val at = Api.origin(f.at).substringAfter("://"); Press(f.name?.let { "$it  ·  $at" } ?: at, { connect(f.at.toString()) }, Modifier.testTag("found"), strong = true) }
            Press(if (s.looking) "Looking…" else "Look again", s::again); Press("Type the address", { typing = true })
        }
    }
}

/** Someone who is signed in confirms this phone: in its own browser, or on another device with the code. */
@Composable fun SignInPage(api: Api, device: String, token: (String) -> Unit, other: () -> Unit) {
    val p = rememberPairing(api, device, token); val web = LocalUriHandler.current; var none by remember { mutableStateOf(false) }
    Middle {
        Logo(); Heading("Sign in")
        Dim("Open Alcova in this phone's browser and confirm there. Then come back here.")
        Press("Open the browser", { p.shown?.let { none = runCatching { web.openUri(Api.origin(api.base) + it.link) }.isFailure } }, strong = true)
        if (none) Text("There is no browser that opens it.", color = Ink.bad)
        Dim("Or where you are signed in already, go to Settings, Account, “Sign in a device”, and type this code.")
        Text(p.shown?.code?.chunked(3)?.joinToString(" ") ?: "··· ···", Modifier.testTag("code"), color = Ink.accent, fontSize = 40.sp, fontWeight = FontWeight.Bold, letterSpacing = 3.sp)
        p.problem?.let { Text("$it.", color = Ink.bad) }
        Dim(Api.origin(api.base)); Press("Another server", other)
    }
}
