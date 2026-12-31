package io.github.mrx31415.alcova.phone

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import io.github.mrx31415.alcova.core.Speed
import io.github.mrx31415.alcova.core.Turning
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Playing
import kotlinx.coroutines.flow.first

/** Where the wheel is while a finger holds it. */
class Wheel {
    var middle by mutableStateOf<Offset?>(null); internal set
    var finger by mutableStateOf(Offset.Zero); internal set
    var turning by mutableStateOf<Turning?>(null); internal set
    var speed by mutableStateOf<Speed?>(null); internal set
}
/** Rest a finger on the video, or move it, and turn around that place. A short tap is left for others, also for a button that lies there. `mine` says where it may begin. */
fun Modifier.wheel(w: Wheel, v: Playing, mine: (Offset, IntSize) -> Boolean, tick: () -> Unit, turned: () -> Unit) = pointerInput(v) { awaitEachGesture {
    val first = awaitFirstDown(requireUnconsumed = false); val edge = 24.dp.toPx(); val from = first.position
    // The phone's own gesture for going back starts at the edge.
    if (v.length <= 0 || from.x < edge || from.x > size.width - edge || !mine(from, size)) return@awaitEachGesture
    var now = from; var gone = false
    withTimeoutOrNull(280) { while (!gone && (now - from).getDistance() < 10.dp.toPx()) { val e = awaitPointerEvent(); val c = e.changes.firstOrNull { it.id == first.id }; if (c == null || !c.pressed || c.isConsumed || e.changes.count { it.pressed } > 1) gone = true else now = c.position } }
    if (gone) return@awaitEachGesture
    val t = Turning(v.at, v.length); var kept = false
    w.middle = from; w.finger = now; w.turning = t; w.speed = null; tick()
    // From here on it comes first, so what lies under the finger isn't pressed as well.
    try { while (true) {
        val e = awaitPointerEvent(PointerEventPass.Initial); val c = e.changes.firstOrNull { it.id == first.id }
        e.changes.forEach { it.consume() }
        // A second finger is something else.
        if (c == null || e.changes.count { it.pressed } > 1) break
        if (!c.pressed) { kept = t.at != t.start; break }
        val d = c.position - from; t.to(d.x / density, d.y / density); w.finger = c.position
        if (t.speed != w.speed) { if (t.speed != null && w.speed != null) tick(); w.speed = t.speed }
        if (t.at != v.at) v.look(t.at)
    } } finally { w.middle = null; w.turning = null; if (kept) turned(); if (v.held) v.settle(kept) }
} }
@Composable fun WheelShape(w: Wheel) { val m = w.middle ?: return; val accent = Ink.playAccent; Canvas(Modifier.fillMaxSize()) {
    for (s in Speed.entries.reversed()) { val on = w.speed == s; drawCircle(Color.Black, s.to.dp.toPx(), m, alpha = .35f); drawCircle(if (on) accent else Color.White, s.to.dp.toPx(), m, alpha = if (on) 1f else .5f, style = Stroke((if (on) 3.dp else 1.5.dp).toPx())) }
    if (w.speed != null) drawCircle(accent, 9.dp.toPx(), w.finger)
} }
