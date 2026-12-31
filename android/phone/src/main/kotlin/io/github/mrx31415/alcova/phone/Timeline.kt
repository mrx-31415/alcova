package io.github.mrx31415.alcova.phone

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.mrx31415.alcova.core.Tracks
import io.github.mrx31415.alcova.core.mostly
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Tile
import io.github.mrx31415.alcova.shared.colour
import io.github.mrx31415.alcova.shared.sheet
import kotlinx.coroutines.flow.first

/** Going along something as wide as the video is long: a tap goes there, and a drag shows what is there until the finger lets go. Up and down stay with the page. */
@Composable fun Modifier.along(length: Double, look: (Double) -> Unit, done: (Boolean) -> Unit): Modifier {
    val l by rememberUpdatedState(look); val d by rememberUpdatedState(done)
    return pointerInput(length) { detectTapGestures { l((it.x / size.width).coerceIn(0f, 1f) * length); d(true) } }
        .pointerInput(length) { detectHorizontalDragGestures({ l((it.x / size.width).coerceIn(0f, 1f) * length) }, { d(true) }, { d(false) }) { c, _ -> c.consume(); l((c.position.x / size.width).coerceIn(0f, 1f) * length) } }
}

/** The whole video on one line: small pictures of it, and below them what happens, in its colour and with its name where that fits. */
@Composable fun Band(t: Tracks?, sheet: ImageBitmap?, length: Double, at: Double, modifier: Modifier = Modifier, empty: Color = Ink.up, film: Boolean = true) {
    val parts = remember(t, length) { t?.mostly(t.upto ?: length).orEmpty() }; val other = Ink.accent
    BoxWithConstraints(modifier.fillMaxWidth().testTag("band")) {
        val wide = maxWidth
        Column(Modifier.clip(RoundedCornerShape(8.dp))) {
            if (film && sheet != null) { val high = 34.dp; val n = (wide / (high * (sheet.width.toFloat() / sheet.height))).toInt().coerceAtLeast(3); Row(Modifier.fillMaxWidth().height(high)) { repeat(n) { Tile(sheet, (it + .5f) / n, Modifier.weight(1f).fillMaxHeight()) } } }
            if (parts.isNotEmpty()) Box(Modifier.fillMaxWidth().height(18.dp).background(empty)) { for (p in parts) {
                val w = wide * ((p.to - p.from) / length).toFloat(); val c = p.track.colour(other)
                Box(Modifier.offset(x = wide * (p.from / length).toFloat()).width((w - 1.dp).coerceAtLeast(1.dp)).fillMaxHeight().background(c), Alignment.CenterStart) {
                    if (w > 56.dp) Text(p.track.name, Modifier.padding(horizontal = 6.dp), color = if (c.luminance() > .3f) Color.Black else Color.White, fontSize = 11.sp, lineHeight = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            } }
        }
        val line = Ink.text
        Canvas(Modifier.matchParentSize()) { val x = (at / length).toFloat().coerceIn(0f, 1f) * size.width; drawRect(Color(0x80000000), Offset(x - 2.dp.toPx(), 0f), Size(4.dp.toPx(), size.height)); drawRect(if (film) Color.White else line, Offset(x - 1.dp.toPx(), 0f), Size(2.dp.toPx(), size.height)) }
    }
}

private val Names = 104.dp; private val High = 26.dp

/** A line for each thing a plugin saw, with its name beside it. How sure it was shows as a shape. One finger goes through all of them at once. */
@Composable fun Lanes(t: Tracks, length: Double, at: Double, modifier: Modifier = Modifier, text: Color = Ink.text, dim: Color = Ink.dim, empty: Color = Ink.up, look: (Double) -> Unit, done: (Boolean) -> Unit, go: (Double) -> Unit) {
    val rows = remember(t) { t.seen }; val other = Ink.accent
    Column(modifier.fillMaxWidth().testTag("lanes")) {
        Box { Column { for (r in rows) { val c = r.colour(other); val on = r.on(at)
            Row(Modifier.fillMaxWidth().height(High), verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.width(Names).fillMaxHeight().clickable(onClickLabel = "Play") { r.starts.firstOrNull()?.let(go) }.padding(end = 8.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
                    Box(Modifier.size(8.dp).background(c, CircleShape)); Text(r.name, color = if (on) text else dim, fontSize = 12.sp, lineHeight = 14.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Box(Modifier.weight(1f).height(High - 6.dp).clip(RoundedCornerShape(4.dp)).background(empty.copy(alpha = empty.alpha * .6f)).drawWithCache {
                    fun x(s: Double) = (s / length * size.width).toFloat().coerceIn(0f, size.width)
                    val shape = Path().apply { if (t.spacing > 0) r.scores.forEachIndexed { i, s -> if (s > 0) { val a = x(i * t.spacing); addRect(Rect(a, size.height * (1 - s / 100f), maxOf(x((i + 1) * t.spacing), a + 1f), size.height)) } } }
                    // One that is only seen for an instant has no stretch, but it has a place.
                    val blocks = r.blocks.ifEmpty { listOfNotNull(r.first?.let { listOf(it, it) }) }.map { b -> val a = x(b[0]); Rect(a, 0f, maxOf(x(b[1]), a + 3.dp.toPx()), size.height) }
                    onDrawBehind {
                        drawPath(shape, c, alpha = .3f)
                        for (b in blocks) { drawRect(c, b.topLeft, b.size, alpha = if (shape.isEmpty) 1f else .45f); if (!shape.isEmpty) clipRect(b.left, b.top, b.right, b.bottom) { drawPath(shape, c) } }
                    }
                })
            }
        } }
            Canvas(Modifier.matchParentSize().padding(start = Names).along(length, look, done).semantics { contentDescription = "Go through what is in the video" }) { drawRect(text, Offset((at / length).toFloat().coerceIn(0f, 1f) * size.width - 1.dp.toPx(), 0f), Size(2.dp.toPx(), size.height)) }
        }
        Row(Modifier.fillMaxWidth().padding(start = Names, top = 2.dp), Arrangement.SpaceBetween) { for (i in 0..3) Text(time(length * i / 3), color = dim, fontSize = 11.sp) }
    }
}
/** What is there at a time, the surest first. */
fun Tracks.there(at: Double): String = seen.filter { it.on(at) }.take(3).joinToString(" · ") { it.name }
