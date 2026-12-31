package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Border
import androidx.tv.material3.ClickableSurfaceDefaults
import androidx.tv.material3.Surface
import androidx.tv.material3.Text
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Finds
import io.github.mrx31415.alcova.core.Looking
import io.github.mrx31415.alcova.core.Track
import io.github.mrx31415.alcova.core.Tracks
import io.github.mrx31415.alcova.core.mostly
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.core.time
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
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
/** One track with its name before it. `block` is the stretch that is chosen, `at` where the video is. */
@Composable fun Lane(r: Track, length: Double, text: Color, empty: Color, other: Color, modifier: Modifier = Modifier, at: Double? = null, block: Int? = null) = Row(modifier.fillMaxWidth().height(26.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
    Text(r.name, Modifier.width(170.dp), color = text, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    Canvas(Modifier.weight(1f).height(14.dp)) {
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
}

@Composable fun SeenPage(a: Alcova, api: Api, page: Page.Seen) {
    val s = page.scene; val length = s.duration ?: 0.0; val scope = rememberCoroutineScope()
    var f by remember { mutableStateOf<Finds?>(null) }; var problem by remember { mutableStateOf<String?>(null) }; var asking by remember { mutableStateOf(false) }
    val at = "/scenes/${s.id}/found"; val live = f?.busy == true
    LaunchedEffect(live) { do {
        try { f = api.get(at); problem = null } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) }
        if (live) delay(1000)
    } while (live) }
    val t = rememberTracks(a, api, s.id, live)
    fun ask(what: suspend () -> Unit) { if (!asking) { asking = true; scope.launch { try { what(); problem = null } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } finally { asking = false } } } }
    LazyColumn(Modifier.fillMaxSize().testTag("seen"), contentPadding = PaddingValues(vertical = Edge), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        item("head") { Column(Modifier.padding(start = Edge, end = Edge, bottom = 14.dp), Arrangement.spacedBy(10.dp)) {
            Heading(a.seeker?.name ?: "Moments"); Dim(s.title, lines = 1)
            f?.let { Text(it.says() + ".", fontSize = 16.sp) }
            if (f?.changed == true && !live) Dim("It has another version or other settings since it last looked.")
            problem?.let { Text("$it.", color = Ink.bad) }
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                // One button, so that it keeps the focus when it changes.
                if (a.canEdit && !s.missing) Press(when { live -> "Stop"; f == null || f?.looking == Looking.No -> "Look for moments"; else -> "Look again" }, {
                    if (live) ask { api.delete("$at/look"); f = api.get(at) } else ask { f = api.post("$at/look", emptyMap<String, String>()) }
                }, Modifier.remembered(page, "look", true), strong = true)
                Press("Play", { a.go(Page.Play(s.id, 0.0)) }, Modifier.remembered(page, "play", !a.canEdit || s.missing))
            }
        } }
        val rows = t?.seen.orEmpty()
        if (rows.isNotEmpty() && length > 0) itemsIndexed(rows, { _, r -> "lane-${r.label}" }) { _, r ->
            Surface({ a.go(Page.Play(s.id, r.starts.first())) }, Modifier.padding(horizontal = Edge - 12.dp).fillMaxWidth().remembered(page, "lane-${r.label}"), shape = ClickableSurfaceDefaults.shape(Round), scale = ClickableSurfaceDefaults.scale(focusedScale = 1f),
                colors = ClickableSurfaceDefaults.colors(containerColor = Color.Transparent, focusedContainerColor = Ink.panel, contentColor = Ink.text, focusedContentColor = Ink.text), border = ClickableSurfaceDefaults.border(focusedBorder = Border(BorderStroke(2.dp, Ink.accent), shape = Round)),
            ) { Lane(r, length, Ink.text, Ink.up, Ink.accent, Modifier.padding(horizontal = 12.dp, vertical = 2.dp)) }
        }
        val found = f?.moments.orEmpty()
        if (found.isNotEmpty()) item("found") { Column(Modifier.padding(top = 16.dp)) {
            Heading("Found moments", Modifier.padding(start = Edge)); val sheet = sheet(api, s.sprites)
            LazyRow(contentPadding = PaddingValues(horizontal = Edge, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) { itemsIndexed(found, { _, m -> m.id }) { _, m ->
                PictureCard(m.name, time(m.seconds) + (m.sure?.let { "  ·  ${(it * 100).toInt()}% sure" } ?: ""), Modifier.width(180.dp).remembered(page, "found-${m.id}"), 16f / 9, { a.go(Page.Play(s.id, m.seconds)) }) { if (sheet != null && length > 0) Tile(sheet, (m.seconds / length).toFloat(), Modifier.fillMaxSize()) }
            } }
        } }
    }
}
