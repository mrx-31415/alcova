package io.github.mrx31415.alcova.tv

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Claim
import io.github.mrx31415.alcova.core.Claimed
import io.github.mrx31415.alcova.core.Found
import io.github.mrx31415.alcova.core.Nearby
import io.github.mrx31415.alcova.core.PairDevice
import io.github.mrx31415.alcova.core.Paired
import io.github.mrx31415.alcova.core.Problem
import io.github.mrx31415.alcova.core.say
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable fun Field(value: String, change: (String) -> Unit, hint: String, done: () -> Unit, modifier: Modifier = Modifier, type: KeyboardType = KeyboardType.Text, action: ImeAction = ImeAction.Done) {
    var focused by remember { mutableStateOf(false) }
    val focus = LocalFocusManager.current
    BasicTextField(value, change, modifier.onFocusChanged { focused = it.isFocused }.semantics { contentDescription = hint }.onPreviewKeyEvent { e ->
        // A field would keep the arrows for itself, and with only a remote there is no other way out.
        val to = when (e.key) { Key.DirectionDown -> FocusDirection.Down; Key.DirectionUp -> FocusDirection.Up; else -> null }
        if (to != null && e.type == KeyEventType.KeyDown) focus.moveFocus(to)
        to != null
    }, singleLine = true, textStyle = TextStyle(Ink.text, 18.sp), cursorBrush = SolidColor(Ink.accent), keyboardOptions = KeyboardOptions(keyboardType = type, imeAction = action, autoCorrectEnabled = false), keyboardActions = KeyboardActions { done() }) { inner ->
        Box(Modifier.clip(Round).background(Ink.up).border(2.dp, if (focused) Ink.accent else Color.Transparent, Round).padding(horizontal = 18.dp, vertical = 12.dp)) { if (value.isEmpty()) Dim(hint); inner() }
    }
}

@Composable private fun Logo() = Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) { Image(painterResource(R.drawable.arch), null, Modifier.size(34.dp)); Text("Alcova", fontSize = 26.sp, fontWeight = FontWeight.Bold) }

/** Lists the servers at home. Typing an address is for when there is none, or it is elsewhere. */
@Composable fun AddressPage(before: String, problem: String?, connect: (String) -> Unit) {
    var typing by rememberSaveable { mutableStateOf(problem != null) }
    var typed by rememberSaveable { mutableStateOf(before) }
    val found = remember { mutableStateListOf<Found>() }
    var looking by remember { mutableStateOf(true) }
    var round by remember { mutableIntStateOf(0) }
    val context = LocalContext.current
    LaunchedEffect(round) {
        looking = true; found.clear()
        // The same one may come both ways. The one that told its name is worth more.
        fun add(f: Found) { val i = found.indexOfFirst { it.at == f.at }; if (i < 0) found += f else if (f.name != null) found[i] = f }
        launch { Nearby.announced(context).collect(::add) }
        launch { delay(3000); looking = false }
        Nearby.asked { withContext(Dispatchers.Main) { add(it) } }
    }
    BackHandler(typing) { typing = false }
    // At the top, as the keyboard covers the lower half.
    Column(Modifier.fillMaxSize().padding(Edge), Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally) {
        Logo()
        if (typing) {
            Heading("Where is your Alcova?"); Dim("The address you open it at in a browser, such as 192.0.2.5:8600")
            Field(typed, { typed = it }, "Address", { connect(typed) }, Modifier.width(420.dp).remembered(Page.Main(), "address", true), KeyboardType.Uri, ImeAction.Go)
            if (problem != null) Text("$problem.", color = Ink.bad)
            Press("Connect", { connect(typed) }, strong = true)
        } else {
            Heading(when { found.size > 1 -> "Which Alcova is yours?"; found.size == 1 -> "Is this your Alcova?"; looking -> "Looking for your Alcova…"; else -> "No Alcova found" })
            Dim(if (found.isEmpty() && !looking) "Is it running, and is this device on the same network? You can also type its address." else "On the network this device is on")
            // The first one takes the focus: with one server, OK is all it needs.
            for ((n, f) in found.withIndex()) key(f.at) { val at = Api.origin(f.at).substringAfter("://"); Press(f.name?.let { "$it  ·  $at" } ?: at, { connect(f.at.toString()) }, Modifier.testTag("found").remembered(remember { Page.Main() }, "found", n == 0), strong = true) }
            Press(if (looking) "Looking…" else "Look again", { if (!looking) round++ }, Modifier.remembered(remember { Page.Main() }, "again", true))
            Press("Type the address", { typing = true })
        }
    }
}

/** Shows a code, and waits until someone confirmed it on their phone. */
@Composable fun SignInPage(api: Api, device: String, token: (String) -> Unit, other: () -> Unit) {
    var shown by remember { mutableStateOf<Paired?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(api) {
        while (true) try {
            val p = shown ?: api.post<PairDevice, Paired>("/pairings", PairDevice(device)).also { shown = it }
            problem = null
            delay(2000)
            api.post<Claim, Claimed>("/pairings/claim", Claim(p.secret)).token?.let { token(it); return@LaunchedEffect }
        } catch (e: CancellationException) { throw e } catch (e: Exception) {
            // Too old, or the server started again: another code takes its place.
            if (e is Problem && e.status == 404) shown = null else { problem = say(e); delay(4000) }
        }
    }
    Row(Modifier.fillMaxSize().padding(Edge), Arrangement.spacedBy(56.dp, Alignment.CenterHorizontally), Alignment.CenterVertically) {
        Column(Modifier.widthIn(max = 460.dp), Arrangement.spacedBy(16.dp)) {
            Logo(); Heading("Sign in with your phone")
            Dim("Point its camera at the picture. Or open Alcova where you are signed in, go to Settings, Account, “Sign in a device”, and type this code.")
            Text(shown?.code?.chunked(3)?.joinToString(" ") ?: "··· ···", Modifier.testTag("code"), color = Ink.accent, fontSize = 52.sp, fontWeight = FontWeight.Bold, letterSpacing = 4.sp)
            if (problem != null) Text("$problem.", color = Ink.bad)
            Dim(Api.origin(api.base))
            Press("Another server", other, Modifier.remembered(Page.Main(), "other", true))
        }
        Box(Modifier.size(260.dp).clip(Round).background(Color.White).padding(14.dp)) { shown?.let { Qr(Api.origin(api.base) + it.link) } }
    }
}

@Composable private fun Qr(text: String) {
    val code = remember(text) { QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 0, 0, mapOf(EncodeHintType.MARGIN to 0)) }
    Canvas(Modifier.fillMaxSize().semantics { contentDescription = "Code for the camera of a phone" }) {
        val k = size.minDimension / code.width
        for (y in 0 until code.height) for (x in 0 until code.width) if (code[x, y]) drawRect(Color.Black, Offset(x * k, y * k), Size(k + .5f, k + .5f))
    }
}
