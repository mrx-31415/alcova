package io.github.mrx31415.alcova.phone

import android.view.HapticFeedbackConstants
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.mrx31415.alcova.core.Lock
import io.github.mrx31415.alcova.core.joined
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Asking
import io.github.mrx31415.alcova.shared.Behind
import io.github.mrx31415.alcova.shared.Ink
import kotlinx.coroutines.flow.first

/** Lies over everything, and lets nothing through to it. */
@Composable fun LockPage(a: Alcova, asking: Asking, leave: () -> Unit) {
    BackHandler { if (!a.backInCode()) leave() }
    val focus = LocalFocusManager.current; val view = LocalView.current
    LaunchedEffect(Unit) { focus.clearFocus(true) }
    LaunchedEffect(a.note) { if (a.note != null) view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS) }
    val new = asking as? Asking.New; val what = if (a.drawn) "pattern" else "code"
    val words: @Composable () -> Unit = { Column(Modifier.widthIn(max = 320.dp), Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
        Logo()
        Heading(when { new == null -> if (a.drawn) "Draw your pattern" else "Type your code"; new.first == null -> "Choose a $what"; else -> if (a.drawn) "Draw it once more" else "Type it once more" })
        Text(a.note?.let { "$it." } ?: if (new != null && new.first == null) (if (a.drawn) "Join at least ${Lock.SHORTEST} dots." else "${Lock.SHORTEST} to ${Lock.LONGEST} digits.") else "", color = if (a.note != null) Ink.bad else Ink.dim, fontSize = 14.sp, textAlign = TextAlign.Center, minLines = 2)
        if (!a.drawn) Row(Modifier.height(20.dp).semantics { contentDescription = "${a.pressed.length} typed" }, Arrangement.spacedBy(10.dp), Alignment.CenterVertically) { repeat(maxOf(Lock.SHORTEST, a.pressed.length)) { if (it < a.pressed.length) Box(Modifier.size(12.dp).background(Ink.accent, CircleShape)) else Box(Modifier.size(12.dp).border(2.dp, Ink.dim, CircleShape)) } }
        if (new != null) TextButton(a::keepCode) { Text("Cancel") }
    } }
    val keys: @Composable () -> Unit = { if (a.drawn) Dots(a::drew) else Digits(a) }
    Surface(Modifier.fillMaxSize().testTag("lock"), color = Ink.bg, contentColor = Ink.text) { Behind(a); BoxWithConstraints(Modifier.safeDrawingPadding().padding(16.dp)) {
        if (maxWidth > maxHeight) Row(Modifier.fillMaxSize(), Arrangement.SpaceEvenly, Alignment.CenterVertically) { words(); keys() }
        else Column(Modifier.fillMaxSize(), Arrangement.spacedBy(28.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) { words(); keys() }
    } }
}

@Composable private fun Digits(a: Alcova) { val view = LocalView.current; BoxWithConstraints { val size = minOf(72.dp, (maxHeight - 36.dp) / 4)
    @Composable fun key(label: String, says: String = label, strong: Boolean = false, press: () -> Unit) = Surface({ view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP); press() }, Modifier.size(size).semantics { contentDescription = says }, shape = CircleShape, color = if (strong) Ink.accent else Ink.up, contentColor = if (strong) Ink.on else Ink.text) { Box(contentAlignment = Alignment.Center) { Text(label, fontSize = if (label.length > 1) 17.sp else 24.sp, fontWeight = FontWeight.Medium) } }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        for (r in listOf("123", "456", "789")) Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) { for (c in r) key("$c") { a.press(c) } }
        Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) { key("⌫", "Take back the last one") { if (a.pressed.isNotEmpty()) a.backInCode() }; key("0") { a.press('0') }; key("OK", strong = true, press = a::codeDone) }
    }
} }

/** Nine dots to join with a finger. */
@Composable private fun Dots(done: (String) -> Unit) {
    var dots by remember { mutableStateOf("") }; var finger by remember { mutableStateOf<Offset?>(null) }; val view = LocalView.current; val end by rememberUpdatedState(done)
    val line = Ink.accent; val dot = Ink.dim
    fun Size.of(c: Char) = Offset(width * ((c - '1') % 3 * 2 + 1) / 6, height * ((c - '1') / 3 * 2 + 1) / 6)
    Canvas(Modifier.sizeIn(maxWidth = 300.dp, maxHeight = 300.dp).fillMaxSize().aspectRatio(1f).testTag("dots").semantics { contentDescription = "Nine dots to join. A code of digits is easier with a screen reader" }.pointerInput(Unit) { awaitEachGesture {
        val first = awaitFirstDown(); dots = ""
        fun at(p: Offset) { finger = p; val s = Size(size.width.toFloat(), size.height.toFloat()); ('1'..'9').firstOrNull { (s.of(it) - p).getDistance() < s.width * .11f }?.let { val n = joined(dots, it); if (n != dots) { dots = n; view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP) } } }
        try {
            at(first.position)
            while (true) { val c = awaitPointerEvent().changes.firstOrNull { it.id == first.id } ?: break; c.consume(); if (!c.pressed) { if (dots.isNotEmpty()) end(dots); break }; c.historical.forEach { at(it.position) }; at(c.position) }
        } finally { dots = ""; finger = null }
    } }) {
        val l = dots.map { size.of(it) }; for ((p, q) in l.zipWithNext()) drawLine(line, p, q, 6.dp.toPx(), StrokeCap.Round); finger?.let { f -> l.lastOrNull()?.let { drawLine(line, it, f, 6.dp.toPx(), StrokeCap.Round, alpha = .5f) } }
        for (c in '1'..'9') if (c in dots) { drawCircle(line, 22.dp.toPx(), size.of(c), alpha = .25f); drawCircle(line, 9.dp.toPx(), size.of(c)) } else drawCircle(dot, 7.dp.toPx(), size.of(c))
    }
}
