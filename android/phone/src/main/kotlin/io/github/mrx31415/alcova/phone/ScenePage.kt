package io.github.mrx31415.alcova.phone

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Found
import io.github.mrx31415.alcova.core.SceneQuery
import io.github.mrx31415.alcova.core.Track
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.MomentPicture
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.Stretches
import io.github.mrx31415.alcova.shared.Strip
import io.github.mrx31415.alcova.shared.Tile
import io.github.mrx31415.alcova.shared.rememberSeeking
import io.github.mrx31415.alcova.shared.rememberTracks
import io.github.mrx31415.alcova.shared.sheet
import kotlinx.coroutines.CancellationException

@Composable fun ScenePage(a: Alcova, api: Api, page: Page.Scene) {
    var x by remember { mutableStateOf(page.scene) }; var problem by remember { mutableStateOf<String?>(null) }; var tries by remember { mutableIntStateOf(0) }
    LaunchedEffect(tries) { try { x = api.get("/scenes/${page.scene.id}"); page.scene = x; problem = null } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } }
    val tracks = rememberTracks(a, api, x.id, false); val on = x.my.resumeAt
    Over(x.title, { a.back() }, listOfNotNull(x.studio?.name, x.date).joinToString(" · ").ifEmpty { null }) { LazyColumn(contentPadding = PaddingValues(bottom = 40.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        // On its side a phone has room for little else, so the cover isn't as high there.
        item("cover") { BoxWithConstraints { Box(Modifier.fillMaxWidth().height(minOf(maxWidth * 9 / 16, 240.dp)).background(Ink.panel).clickable(!x.missing) { a.go(Page.Play(x.id, on)) }, Alignment.Center) {
            x.cover?.let { AsyncImage(api.picture(it, 960), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
            if (!x.missing) Icon(painterResource(R.drawable.play), "Play", Modifier.size(64.dp).clip(CircleShape).background(Color(0x99000000)).padding(12.dp), tint = Color.White)
        } } }
        x.duration?.let { d -> tracks?.let { t -> item("strip") { Strip(t, d, Modifier.padding(horizontal = Side)) } } }
        item("about") { Column(Modifier.padding(horizontal = Side), Arrangement.spacedBy(10.dp)) {
            problem?.let { Text("$it.", color = Ink.bad); Press("Try again", { tries++ }) }
            if (x.missing) Text("The file isn't there. Is its disk connected?", color = Ink.bad)
            else Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) { Press(if (on > 0) "Continue at ${time(on)}" else "Play", { a.go(Page.Play(x.id, on)) }, strong = true); if (on > 0) Press("From the start", { a.go(Page.Play(x.id, 0.0)) }) }
            a.seeker?.let { Press(it.name, { a.go(Page.Seen(x)) }) }
            Dim(listOfNotNull(x.duration?.let(::time), x.height?.let { if (it >= 2000) "4K" else "${it}p" }, x.my.rating?.let { "rated $it" }).joinToString("  ·  "))
            x.details?.let { Text(it, fontSize = 15.sp, lineHeight = 22.sp) }
            if (x.cast.isNotEmpty() || x.tags.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (c in x.cast) AssistChip({ a.some(c.name, SceneQuery.with("performers", c.id)) }, { Text(c.name, color = Ink.accent) }); for (t in x.tags) AssistChip({ a.some(t.name, SceneQuery.with("tags", t.id)) }, { Text(t.name) })
            }
        } }
        if (!x.missing && x.moments.isNotEmpty()) item("moments") { Column { Heading("Moments", Modifier.padding(start = Side, bottom = 8.dp)); LazyRow(contentPadding = PaddingValues(horizontal = Side), horizontalArrangement = Arrangement.spacedBy(12.dp)) { items(x.moments, { it.id }) { m ->
            PictureCard(m.title, time(m.seconds), Modifier.width(160.dp), 16f / 9, { a.go(Page.Play(x.id, m.seconds)) }) { MomentPicture(api, m.id, x.sprites, (m.seconds / (x.duration ?: 1.0)).toFloat()) }
        } } } }
    } }
}

/** What a plugin saw in a scene, and letting it look. */
@Composable fun SeenPage(a: Alcova, api: Api, page: Page.Seen) {
    val s = page.scene; val length = s.duration ?: 0.0; val k = rememberSeeking(api, s.id); val f = k.finds; val t = rememberTracks(a, api, s.id, k.live); val sheet = sheet(api, s.sprites)
    Over(a.seeker?.name ?: "Moments", { a.back() }, s.title) { LazyColumn(contentPadding = PaddingValues(vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item("head") { Column(Modifier.padding(horizontal = Side), Arrangement.spacedBy(10.dp)) {
            f?.let { Text(it.says() + "."); if (it.changed && !k.live) Dim("It has another version or other settings since it last looked.") }; k.problem?.let { Text("$it.", color = Ink.bad) }
            if (a.canEdit && !s.missing) Press(k.label, k::press, strong = true)
        } }
        if (length > 0) items(t?.seen.orEmpty(), { it.label }) { r -> Lane(r, length, Ink.text, Ink.up, Ink.accent) { a.go(Page.Play(s.id, it)) } }
        if (!f?.moments.isNullOrEmpty()) { item("found") { Heading("Found moments", Modifier.padding(start = Side, top = 10.dp)) }; items(f.moments, { it.id }) { m ->
            Row(Modifier.fillMaxWidth().clickable { a.go(Page.Play(s.id, m.seconds)) }.padding(horizontal = Side, vertical = 4.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Box(Modifier.width(120.dp).aspectRatio(16f / 9).clip(Round).background(Ink.panel)) { if (sheet != null && length > 0) Tile(sheet, (m.seconds / length).toFloat(), Modifier.fillMaxSize()) }
                Column { Text(m.name, fontWeight = FontWeight.Medium); Dim(time(m.seconds) + (m.sure?.let { "  ·  ${(it * 100).toInt()}% sure" } ?: "")) }
            }
        } }
    } }
}
/** One track with its name above it. A tap on a stretch goes to its start, and one beside them to the next. */
@Composable fun Lane(r: Track, length: Double, text: Color, empty: Color, other: Color, at: Double? = null, go: (Double) -> Unit) = Column(Modifier.fillMaxWidth().pointerInput(r, length) {
    detectTapGestures { p -> val t = ((p.x - Side.toPx()) / (size.width - 2 * Side.toPx())).coerceIn(0f, 1f) * length; r.starts.getOrNull(r.at(t))?.let(go) }
}.semantics(mergeDescendants = true) { onClick("Play") { r.starts.firstOrNull()?.let(go); true } }.padding(horizontal = Side, vertical = 6.dp), Arrangement.spacedBy(4.dp)) { Text(r.name, color = text, fontSize = 14.sp, maxLines = 1); Stretches(r, length, text, empty, other, Modifier.fillMaxWidth(), at) }
