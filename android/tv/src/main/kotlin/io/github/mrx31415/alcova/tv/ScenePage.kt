package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ClickableSurfaceDefaults
import androidx.tv.material3.Surface
import androidx.tv.material3.Text
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Cast
import io.github.mrx31415.alcova.core.SceneTime
import io.github.mrx31415.alcova.core.day
import io.github.mrx31415.alcova.core.outOfTen
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.MomentPicture
import io.github.mrx31415.alcova.shared.Name
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Strip
import io.github.mrx31415.alcova.shared.Tight
import io.github.mrx31415.alcova.shared.heading
import io.github.mrx31415.alcova.shared.rememberSparks
import io.github.mrx31415.alcova.shared.rememberTracks
import io.github.mrx31415.alcova.shared.round
import io.github.mrx31415.alcova.shared.small
import kotlinx.coroutines.CancellationException

@Composable fun ScenePage(a: Alcova, api: Api, page: Page.Scene) {
    var s by remember { mutableStateOf(page.scene) }; var whole by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    var tries by remember { mutableStateOf(0) }
    LaunchedEffect(tries) { try { s = api.get("/scenes/${page.scene.id}"); page.scene = s; whole = true; problem = null } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } }
    val x = s
    val tracks = rememberTracks(a, api, x.id, false); val liked = rememberSparks(api, scene = x.id)
    BoxWithConstraints(Modifier.fillMaxSize()) { val high = maxHeight
        // It fades into the painting, whatever that is there.
        if (x.cover != null) {
            // The server has this width ready. A larger one it would have to make first.
            val context = LocalContext.current; val small = api.picture(x.cover!!, 480)
            AsyncImage(ImageRequest.Builder(context).data(api.picture(x.cover!!, 960)).placeholderMemoryCacheKey(small).build(), null, Modifier.align(Alignment.TopEnd).fillMaxWidth(.72f).fillMaxHeight().graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
                drawContent()
                drawRect(Brush.horizontalGradient(0f to Color.Transparent, .5f to Color.Black.copy(alpha = .4f), 1f to Color.Black.copy(alpha = .92f)), blendMode = BlendMode.DstIn)
                drawRect(Brush.verticalGradient(.45f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
            }, contentScale = ContentScale.Crop)
        }
        // At the bottom while there is room. With moments there may not be, and it moves along with the focus.
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).heightIn(min = high).padding(vertical = 30.dp), Arrangement.Bottom) {
            Column(Modifier.padding(horizontal = Edge).widthIn(max = 620.dp), Arrangement.spacedBy(10.dp)) {
                Column {
                    if (x.studio != null || x.date != null) Row { x.studio?.let { Text(it.name, color = Ink.accent, fontSize = 15.sp, fontWeight = FontWeight.SemiBold) }; x.date?.let { Dim((if (x.studio != null) "  ·  " else "") + day(it)) } }
                    Text(heading(x.title), style = Tight, fontSize = 40.sp, lineHeight = 42.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
                run {
                    Row { Dim(listOfNotNull(x.duration?.let(::time), x.height?.let { if (it >= 2000) "4K" else "${it}p" }, x.my.plays.takeIf { it > 0 }?.let { if (it == 1) "watched once" else "watched $it times" }).joinToString("  ·  ")); x.my.rating?.let { Text("   ★ ${outOfTen(it)}", color = Ink.third, fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold) } }
                    if (x.cast.isNotEmpty()) LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp), contentPadding = PaddingValues(vertical = 2.dp)) { itemsIndexed(x.cast, { _, c -> c.id }) { _, c -> Who(api, c, { a.person(c.id, c.name, c.picture) }, Modifier.remembered(page, "who-${c.id}")) } }
                    x.details?.let { Dim(it, lines = if (x.moments.isEmpty()) 4 else 2) }
                    if (x.tags.isNotEmpty()) Dim(x.tags.joinToString("  ·  ") { it.name }, lines = 1)
                    x.duration?.let { d -> tracks?.let { t -> Strip(t, d, Modifier.padding(top = 4.dp)) } }
                    if (x.missing) Text("The file isn't there. Is its disk connected?", color = Ink.bad)
                    else Row(Modifier.padding(top = 8.dp), Arrangement.spacedBy(12.dp)) {
                        val on = x.my.resumeAt
                        if (on <= 0 && page.focus == "start") page.focus = "play"
                        if (on > 0) { Press("Continue at ${time(on)}", { a.go(Page.Play(x.id, on)) }, Modifier.remembered(page, "play", true), strong = true); Press("From the start", { a.go(Page.Play(x.id, 0.0)) }, Modifier.remembered(page, "start")) }
                        else Press("Play", { a.go(Page.Play(x.id, 0.0)) }, Modifier.remembered(page, "play", true), strong = true)
                        SparkPress(liked, x.my.sparks, page)
                        a.seeker?.let { Press(it.name, { a.go(Page.Seen(x)) }, Modifier.remembered(page, "seen")) }
                    }
                }
                liked.problem?.let { Text("$it.", color = Ink.bad) }
                problem?.let { Text("$it.", color = Ink.bad); Press("Try again", { tries++ }, Modifier.remembered(page, "again", true)) }
            }
            if (!x.missing && x.moments.isNotEmpty()) {
                val menus = LocalMenus.current
                Row(Modifier.padding(start = Edge, top = 14.dp), Arrangement.spacedBy(14.dp), Alignment.Bottom) { Heading("Moments"); holding(a.me, "moment")?.let { Dim(it) } }
                LazyRow(contentPadding = PaddingValues(horizontal = Edge, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                    itemsIndexed(x.moments, { _, m -> m.id }) { _, m ->
                        PlaceCard(a, api, page, "moment-${m.id}", m.title, time(m.seconds), 180.dp, m.picture, m.clip, { a.go(Page.Play(x.id, m.seconds)) }, offered(a, "moment", m.title) { SceneTime.of(x.id, m.seconds, m.end) }?.let { o -> { menus.open = o } }, x.sprites, (m.seconds / (x.duration ?: 1.0)).toFloat())
                    }
                }
            }
            if (!x.missing && liked.places.isNotEmpty()) { Heading("Sparks", Modifier.padding(start = Edge, top = 14.dp)); SparkRow(a, api, page, liked.places, x.cast, x.sprites, x.duration) }
        }
    }
}

/** Someone in it. OK shows what else they are in. */
@Composable private fun Who(api: Api, c: Cast, onClick: () -> Unit, modifier: Modifier) = Surface(onClick, modifier, shape = ClickableSurfaceDefaults.shape(round(14)), scale = ClickableSurfaceDefaults.scale(focusedScale = 1f),
    colors = ClickableSurfaceDefaults.colors(containerColor = Ink.up.copy(alpha = .8f), contentColor = Ink.text, focusedContainerColor = Ink.accent, focusedContentColor = Ink.on)) {
    Row(Modifier.padding(4.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Box(Modifier.size(36.dp, 48.dp).clip(round(11)).background(Ink.panel), Alignment.Center) { if (c.picture != null) AsyncImage(api.picture(c.picture!!, 480), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) else Text(c.name.split(' ').filter(String::isNotEmpty).take(2).joinToString("") { it.take(1) }, style = Tight, color = Ink.dim, fontSize = 15.sp) }
        Column(Modifier.padding(end = 10.dp)) { Text(c.name, style = Name, fontSize = 15.sp, lineHeight = 18.sp, maxLines = 1); c.age?.let { Text("$it at the time", fontSize = 12.sp, lineHeight = 15.sp) } }
    }
}
