package io.github.mrx31415.alcova.phone

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Found
import io.github.mrx31415.alcova.core.SceneQuery
import io.github.mrx31415.alcova.core.day
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.MomentPicture
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.Tile
import io.github.mrx31415.alcova.shared.Wash
import io.github.mrx31415.alcova.shared.rememberFrames
import io.github.mrx31415.alcova.shared.rememberSeeking
import io.github.mrx31415.alcova.shared.rememberTracks
import io.github.mrx31415.alcova.shared.sheet
import io.github.mrx31415.alcova.shared.told
import kotlin.math.abs
import kotlinx.coroutines.CancellationException

@Composable fun ScenePage(a: Alcova, api: Api, page: Page.Scene) {
    var x by remember { mutableStateOf(page.scene) }; var problem by remember { mutableStateOf<String?>(null) }; var tries by remember { mutableIntStateOf(0) }
    LaunchedEffect(tries) { told(); try { x = api.get("/scenes/${page.scene.id}"); page.scene = x; problem = null } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } }
    val tracks = rememberTracks(a, api, x.id, false); val on = x.my.resumeAt; val sheet = sheet(api, x.sprites); val frames = rememberFrames(api, x.id); var aim by remember { mutableStateOf<Double?>(null) }
    Box { Wash(a, api, x.cover); Over(x.title, { a.back() }, listOfNotNull(x.studio?.name, x.date?.let(::day)).joinToString(" · ").ifEmpty { null }) { LazyColumn(contentPadding = PaddingValues(bottom = 40.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        // On its side a phone has room for little else, so the cover isn't as high there.
        item("cover") { BoxWithConstraints { Box(Modifier.fillMaxWidth().height(minOf(maxWidth * 9 / 16, 240.dp)).background(Ink.panel).clickable(!x.missing) { a.go(Page.Play(x.id, on)) }, Alignment.Center) {
            x.cover?.let { AsyncImage(api.picture(it, 960), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
            // Going along the line below shows the video here.
            aim?.let { t -> val p = frames.picture; if (p != null) Image(p, null, Modifier.fillMaxSize().background(Color.Black)) else sheet?.let { Tile(it, (t / (x.duration ?: 1.0)).toFloat(), Modifier.fillMaxHeight().aspectRatio(it.width.toFloat() / it.height)) }
                Text(listOf(time(t), tracks?.there(t).orEmpty()).filter { it.isNotEmpty() }.joinToString("   "), Modifier.align(Alignment.BottomStart).padding(8.dp).clip(RoundedCornerShape(6.dp)).background(Color(0xb3000000)).padding(horizontal = 8.dp, vertical = 3.dp), color = Color.White, fontSize = 13.sp, fontWeight = FontWeight.SemiBold) }
            if (!x.missing && aim == null) Icon(painterResource(R.drawable.play), "Play", Modifier.size(64.dp).clip(CircleShape).background(Color(0x99000000)).padding(12.dp), tint = Color.White)
        } } }
        x.duration?.let { d -> if (d > 0 && !x.missing && (tracks != null || sheet != null)) item("strip") { Band(tracks, sheet, d, aim ?: on, Modifier.padding(horizontal = Side).along(d, { t -> frames.to(t, aim.let { it != null && abs(it - t) < 10 }); aim = t }) { keep -> val t = aim; aim = null; frames.clear(); if (keep && t != null) a.go(Page.Play(x.id, t)) }) } }
        item("about") { Column(Modifier.padding(horizontal = Side), Arrangement.spacedBy(10.dp)) {
            problem?.let { Text("$it.", color = Ink.bad); Press("Try again", { tries++ }) }
            if (x.missing) Text("The file isn't there. Is its disk connected?", color = Ink.bad)
            else Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) { Press(if (on > 0) "Continue at ${time(on)}" else "Play", { a.go(Page.Play(x.id, on)) }, strong = true); if (on > 0) Press("From the start", { a.go(Page.Play(x.id, 0.0)) }) }
            a.seeker?.let { Press(it.name, { a.go(Page.Seen(x)) }) }
            Dim(listOfNotNull(x.duration?.let(::time), x.height?.let { if (it >= 2000) "4K" else "${it}p" }, x.my.plays.takeIf { it > 0 }?.let { if (it == 1) "watched once" else "watched $it times" }).joinToString("  ·  "))
            MyStars(api, "scene", x.id, x.my) { m -> x = x.copy(my = m); page.scene = x }
            if (x.cast.isNotEmpty()) LazyRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) { items(x.cast, { it.id }) { c -> Column(Modifier.width(84.dp).clip(Round).clickable(onClickLabel = "Open") { a.person(c.id, c.name) }) {
                Face(api, c.name, c.picture, Modifier.fillMaxWidth().aspectRatio(3f / 4)); Text(c.name, Modifier.padding(top = 4.dp), fontSize = 13.sp, lineHeight = 16.sp, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis); c.age?.let { Dim("$it then") }
            } } }
            x.details?.let { Passage(it) }
            x.studio?.let { s -> AssistChip({ a.some(s.name, SceneQuery.with("studio", s.id)) }, { Text(s.name, color = Ink.accent) }) }
            if (x.tags.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (t in x.tags) AssistChip({ a.some(t.name, SceneQuery.with("tags", t.id)) }, { Text(t.name) })
            }
        } }
        if (!x.missing && x.moments.isNotEmpty()) item("moments") { Column { Heading("Moments", Modifier.padding(start = Side, bottom = 8.dp)); LazyRow(contentPadding = PaddingValues(horizontal = Side), horizontalArrangement = Arrangement.spacedBy(12.dp)) { items(x.moments, { it.id }) { m ->
            PictureCard(m.title, time(m.seconds), Modifier.width(160.dp), 16f / 9, { a.go(Page.Play(x.id, m.seconds)) }) { MomentPicture(api, m.id, x.sprites, (m.seconds / (x.duration ?: 1.0)).toFloat()) }
        } } } }
    } } }
}

/** What a plugin saw in a scene, and letting it look. The picture on top follows the finger, and a tap on it plays from there. */
@Composable fun SeenPage(a: Alcova, api: Api, page: Page.Seen) {
    val s = page.scene; val length = s.duration ?: 0.0; val k = rememberSeeking(api, s.id); val f = k.finds; val t = rememberTracks(a, api, s.id, k.live); val sheet = sheet(api, s.sprites); val frames = rememberFrames(api, s.id)
    var at by rememberSaveable { mutableDoubleStateOf(s.my.resumeAt) }
    // Letting go stays there. The exact frame comes a moment later.
    val look = { x: Double -> if (!s.missing) frames.to(x, abs(x - at) < 10); at = x }
    Over(a.seeker?.name ?: "Moments", { a.back() }, s.title) {
        if (length > 0) Column(Modifier.padding(bottom = 8.dp)) {
            BoxWithConstraints { Box(Modifier.fillMaxWidth().height(minOf(maxWidth * 9 / 16, 200.dp)).background(Color.Black).clickable(!s.missing, onClickLabel = "Play from ${time(at)}") { a.go(Page.Play(s.id, at)) }, Alignment.Center) {
                val p = frames.picture
                if (p != null) Image(p, null, Modifier.fillMaxSize()) else if (sheet != null) Tile(sheet, (at / length).toFloat(), Modifier.fillMaxHeight().aspectRatio(sheet.width.toFloat() / sheet.height))
                Text(listOf(time(at), t?.there(at).orEmpty()).filter { it.isNotEmpty() }.joinToString("   "), Modifier.align(Alignment.BottomStart).padding(8.dp).clip(RoundedCornerShape(6.dp)).background(Color(0xb3000000)).padding(horizontal = 8.dp, vertical = 3.dp), color = Color.White, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                if (!s.missing) Icon(painterResource(R.drawable.play), null, Modifier.align(Alignment.BottomEnd).padding(8.dp).size(40.dp).clip(CircleShape).background(Ink.playAccent).padding(8.dp), tint = Color.Black)
            } }
            Band(t, sheet, length, at, Modifier.padding(horizontal = Side, vertical = 8.dp).along(length, look) {})
        }
        LazyColumn(contentPadding = PaddingValues(bottom = 32.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            // Its place is there from the start, or the list would begin below it once it comes.
            item("lanes") { if (t != null && length > 0) Lanes(t, length, at, Modifier.padding(horizontal = Side), look = look, done = {}, go = look) }
            item("head") { Row(Modifier.padding(horizontal = Side), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) { f?.let { Text(it.says() + ".", fontSize = 14.sp); if (it.changed && !k.live) Dim("It has another version or other settings since it last looked.") }; k.problem?.let { Text("$it.", color = Ink.bad) } }
                if (a.canEdit && !s.missing) Press(k.label, k::press, strong = t == null || k.live)
            } }
            if (!f?.moments.isNullOrEmpty()) { item("found") { Heading("Found moments", Modifier.padding(start = Side, top = 10.dp)) }; items(f.moments, { it.id }) { m ->
                Row(Modifier.fillMaxWidth().clickable { look(m.seconds) }.padding(horizontal = Side, vertical = 4.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                    Box(Modifier.width(120.dp).aspectRatio(16f / 9).clip(Round).background(Ink.panel)) { if (sheet != null && length > 0) Tile(sheet, (m.seconds / length).toFloat(), Modifier.fillMaxSize()) }
                    Column { Text(m.name, fontWeight = FontWeight.Medium); Dim(time(m.seconds) + (m.sure?.let { "  ·  ${(it * 100).toInt()}% sure" } ?: "")) }
                }
            } }
        }
    }
}
