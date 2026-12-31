package io.github.mrx31415.alcova.shared

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Finds
import io.github.mrx31415.alcova.core.Looking
import io.github.mrx31415.alcova.core.Track
import io.github.mrx31415.alcova.core.Tracks
import io.github.mrx31415.alcova.core.mostly
import io.github.mrx31415.alcova.core.say
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** What a plugin saw over the video. Read again each second while it looks. Without such a plugin nothing is asked. */
@Composable fun rememberTracks(a: Alcova, api: Api, scene: Long, live: Boolean): Tracks? {
    var t by remember(scene) { mutableStateOf<Tracks?>(null) }; val on = a.seeker != null
    LaunchedEffect(scene, live, on) { if (on) do {
        try { t = api.get("/scenes/$scene/tracks") } catch (e: CancellationException) { throw e } catch (_: Exception) { /* The page is fine without. */ }
        if (live) delay(1000)
    } while (live) }
    return t?.takeIf { it.seen.isNotEmpty() || it.upto != null }
}
fun Track.colour(other: Color): Color = color?.removePrefix("#")?.takeIf { it.length == 6 }?.toLongOrNull(16)?.let { Color(0xff000000 or it) } ?: other

/** One line for the whole video, in the colours of what happens. */
@Composable fun Strip(t: Tracks, length: Double, modifier: Modifier = Modifier, empty: Color = Ink.up, other: Color = Ink.accent) {
    val parts = remember(t, length) { t.mostly(t.upto ?: length) }
    if (parts.isNotEmpty()) Canvas(modifier.fillMaxWidth().height(6.dp).testTag("strip")) {
        drawRoundRect(empty, cornerRadius = CornerRadius(3.dp.toPx()))
        // A little space between two, or neighbours of a similar colour look like one.
        for (p in parts) { val x = (p.from / length * size.width).toFloat(); drawRoundRect(p.track.colour(other), Offset(x, 0f), Size(((p.to - p.from) / length * size.width).toFloat().minus(2f).coerceAtLeast(2f), size.height), CornerRadius(3.dp.toPx())) }
    }
}
/** The stretches of one track. `block` is the one that is chosen, `at` where the video is. */
@Composable fun Stretches(r: Track, length: Double, text: Color, empty: Color, other: Color, modifier: Modifier = Modifier, at: Double? = null, block: Int? = null) = Canvas(modifier.height(14.dp)) {
    val c = r.colour(other); val round = CornerRadius(3.dp.toPx())
    fun x(t: Double) = (t / length * size.width).toFloat().coerceIn(0f, size.width)
    drawRoundRect(empty, Offset(0f, size.height / 2 - 1.dp.toPx()), Size(size.width, 2.dp.toPx()))
    // One that is only seen for an instant has no stretch, but it has a place.
    for ((i, b) in r.blocks.ifEmpty { listOfNotNull(r.first?.let { listOf(it, it) }) }.withIndex()) {
        val o = Offset(x(b[0]), 0f); val s = Size((x(b[1]) - x(b[0])).coerceAtLeast(4.dp.toPx()), size.height)
        drawRoundRect(c, o, s, round, alpha = if (block == null || i == block) 1f else .55f)
        if (i == block) drawRoundRect(text, o - Offset(3.dp.toPx(), 3.dp.toPx()), Size(s.width + 6.dp.toPx(), s.height + 6.dp.toPx()), CornerRadius(5.dp.toPx()), Stroke(2.dp.toPx()))
    }
    if (at != null) drawRect(text, Offset(x(at) - 1.dp.toPx(), -4.dp.toPx()), Size(2.dp.toPx(), size.height + 8.dp.toPx()))
}

/** The plugin that finds moments, for one scene: how far it is, and letting it look or stop. */
class Seeking(private val api: Api, scene: Long, private val scope: CoroutineScope) {
    private val at = "/scenes/$scene/found"
    var finds by mutableStateOf<Finds?>(null); private set
    var problem by mutableStateOf<String?>(null); private set
    private var asking = false
    val live get() = finds?.busy == true
    val label get() = when { live -> "Stop"; finds == null || finds?.looking == Looking.No -> "Look for moments"; else -> "Look again" }
    internal suspend fun read() { try { finds = api.get(at); problem = null } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } }
    fun press() { if (asking) return; asking = true; scope.launch { try {
        if (live) { api.delete("$at/look"); finds = api.get(at) } else finds = api.post("$at/look", emptyMap<String, String>())
        problem = null
    } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } finally { asking = false } } }
}
@Composable fun rememberSeeking(api: Api, scene: Long): Seeking {
    val scope = rememberCoroutineScope(); val s = remember(api, scene) { Seeking(api, scene, scope) }; val live = s.live
    LaunchedEffect(s, live) { do { s.read(); if (live) delay(1000) } while (live) }
    return s
}
