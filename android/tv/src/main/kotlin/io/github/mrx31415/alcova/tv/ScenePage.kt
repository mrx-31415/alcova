package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.MomentPicture
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Strip
import io.github.mrx31415.alcova.shared.rememberTracks
import kotlinx.coroutines.CancellationException

@Composable fun ScenePage(a: Alcova, api: Api, page: Page.Scene) {
    var s by remember { mutableStateOf(page.scene) }; var whole by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    var tries by remember { mutableStateOf(0) }
    LaunchedEffect(tries) { try { s = api.get("/scenes/${page.scene.id}"); page.scene = s; whole = true; problem = null } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } }
    val x = s
    val tracks = rememberTracks(a, api, x.id, false)
    Box(Modifier.fillMaxSize()) {
        if (x.cover != null) Box(Modifier.align(Alignment.TopEnd).fillMaxWidth(.72f).fillMaxHeight()) {
            // The server has this width ready. A larger one it would have to make first.
            val context = LocalContext.current; val small = api.picture(x.cover!!, 480)
            AsyncImage(ImageRequest.Builder(context).data(api.picture(x.cover!!, 960)).placeholderMemoryCacheKey(small).build(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
            Box(Modifier.fillMaxSize().background(Brush.horizontalGradient(listOf(Ink.bg, Ink.bg.copy(alpha = .55f), Ink.bg.copy(alpha = .1f)))))
            Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to Ink.bg.copy(alpha = 0f), .55f to Ink.bg.copy(alpha = .1f), 1f to Ink.bg)))
        }
        Column(Modifier.fillMaxSize().padding(vertical = Edge), Arrangement.Bottom) {
            Column(Modifier.padding(horizontal = Edge).widthIn(max = 620.dp), Arrangement.spacedBy(10.dp)) {
                Text(x.title, fontSize = 34.sp, lineHeight = 40.sp, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                run {
                    Dim(listOfNotNull(x.studio?.name, x.date, x.duration?.let(::time), x.height?.let { if (it >= 2000) "4K" else "${it}p" }, x.my.rating?.let { "rated $it" }).joinToString("  ·  "))
                    if (x.cast.isNotEmpty()) Text(x.cast.joinToString(", ") { it.name }, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    x.details?.let { Dim(it, lines = if (x.moments.isEmpty()) 4 else 2) }
                    if (x.tags.isNotEmpty()) Dim(x.tags.joinToString("  ·  ") { it.name }, lines = 1)
                    x.duration?.let { d -> tracks?.let { t -> Strip(t, d, Modifier.padding(top = 4.dp)) } }
                    if (x.missing) Text("The file isn't there. Is its disk connected?", color = Ink.bad)
                    else Row(Modifier.padding(top = 8.dp), Arrangement.spacedBy(12.dp)) {
                        val on = x.my.resumeAt
                        if (on <= 0 && page.focus == "start") page.focus = "play"
                        if (on > 0) { Press("Continue at ${time(on)}", { a.go(Page.Play(x.id, on)) }, Modifier.remembered(page, "play", true), strong = true); Press("From the start", { a.go(Page.Play(x.id, 0.0)) }, Modifier.remembered(page, "start")) }
                        else Press("Play", { a.go(Page.Play(x.id, 0.0)) }, Modifier.remembered(page, "play", true), strong = true)
                        a.seeker?.let { Press(it.name, { a.go(Page.Seen(x)) }, Modifier.remembered(page, "seen")) }
                    }
                }
                problem?.let { Text("$it.", color = Ink.bad); Press("Try again", { tries++ }, Modifier.remembered(page, "again", true)) }
            }
            if (!x.missing && x.moments.isNotEmpty()) {
                Heading("Moments", Modifier.padding(start = Edge, top = 22.dp))
                LazyRow(contentPadding = PaddingValues(horizontal = Edge, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                    itemsIndexed(x.moments, { _, m -> m.id }) { _, m ->
                        PictureCard(m.title, time(m.seconds), Modifier.width(180.dp).remembered(page, "moment-${m.id}"), 16f / 9, { a.go(Page.Play(x.id, m.seconds)) }) { MomentPicture(api, m.id, x.sprites, (m.seconds / (x.duration ?: 1.0)).toFloat()) }
                    }
                }
            }
        }
    }
}
