package io.github.mrx31415.alcova.tv

import android.view.KeyEvent
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Asking
import io.github.mrx31415.alcova.shared.Behind
import io.github.mrx31415.alcova.shared.Ink
import kotlinx.coroutines.flow.first

/** What a button adds to a code. Null for one that has no part in it. */
fun codeOf(key: Int): Char? = when (key) {
    KeyEvent.KEYCODE_DPAD_UP -> 'U'; KeyEvent.KEYCODE_DPAD_DOWN -> 'D'; KeyEvent.KEYCODE_DPAD_LEFT -> 'L'; KeyEvent.KEYCODE_DPAD_RIGHT -> 'R'
    in KeyEvent.KEYCODE_0..KeyEvent.KEYCODE_9 -> '0' + (key - KeyEvent.KEYCODE_0)
    in KeyEvent.KEYCODE_NUMPAD_0..KeyEvent.KEYCODE_NUMPAD_9 -> '0' + (key - KeyEvent.KEYCODE_NUMPAD_0)
    else -> null
}
private fun sign(c: Char) = when (c) { 'U' -> "↑"; 'D' -> "↓"; 'L' -> "←"; 'R' -> "→"; else -> c.toString() }

/** Lies over everything. It takes no focus: the buttons come from MainActivity. */
@Composable fun LockPage(a: Alcova, asking: Asking, leave: () -> Unit) {
    BackHandler { if (!a.backInCode()) leave() }
    Box(Modifier.fillMaxSize().background(Ink.bg)) { Behind(a) }
    Column(Modifier.fillMaxSize().testTag("lock"), Arrangement.spacedBy(18.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        Logo()
        Heading(when { asking is Asking.Open -> "Press your code, then OK"; (asking as Asking.New).first == null -> "Choose a code"; else -> "Press it once more, then OK" })
        if (asking is Asking.New && asking.first == null) Dim("${io.github.mrx31415.alcova.core.Lock.SHORTEST} to ${io.github.mrx31415.alcova.core.Lock.LONGEST} arrows or digits, then OK. Such as up, up, left, down")
        Row(Modifier.height(40.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            // While choosing one sees what is pressed. Later only how many, as others may look on.
            for (c in a.pressed) if (asking is Asking.New) Text(sign(c), color = Ink.accent, fontSize = 28.sp) else Box(Modifier.size(16.dp).clip(CircleShape).background(Ink.accent))
            if (a.pressed.isEmpty()) repeat(4) { Box(Modifier.size(16.dp).border(2.dp, Ink.up, CircleShape)) }
        }
        Text(a.note?.let { "$it." } ?: "", color = Ink.bad)
        Dim(when { a.pressed.isNotEmpty() -> "Back takes back the last one"; asking is Asking.New -> "Back leaves it as it was"; else -> "" })
    }
}
