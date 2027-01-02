package io.github.mrx31415.alcova.tv

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.draw.scale
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Cast
import io.github.mrx31415.alcova.core.Held
import io.github.mrx31415.alcova.core.Hold
import io.github.mrx31415.alcova.core.SparkPlace
import io.github.mrx31415.alcova.core.sparks
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Moving
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.PlacePicture
import io.github.mrx31415.alcova.shared.Sparks
import io.github.mrx31415.alcova.shared.round
import kotlinx.coroutines.delay

/** A place in a video: its picture, and once the focus rests on it a few seconds of it. */
@Composable fun Glimpse(api: Api, picture: String, clip: String, on: Boolean, sprites: String? = null, part: Float = 0f, cover: String? = null) = Box(Modifier.fillMaxSize()) {
    PlacePicture(api, picture, sprites, part, cover = cover)
    // Going along a row shouldn't make a player for each.
    var rests by remember { mutableStateOf(false) }
    LaunchedEffect(on) { rests = false; if (on) { delay(600); rests = true } }
    if (on && rests) Moving(api, null, remember(clip) { listOf(clip) }, true, Modifier.fillMaxSize())
}

/** A card of such a place, in a row of a page. */
@Composable fun PlaceCard(a: Alcova, api: Api, page: Page, key: String, name: String, sub: String, width: Dp, picture: String, clip: String, onClick: () -> Unit, onHold: (() -> Unit)? = null, sprites: String? = null, part: Float = 0f, cover: String? = null) {
    val menus = LocalMenus.current; var here by remember { mutableStateOf(false) }
    PictureCard(name, sub, Modifier.width(width).onFocusChanged { here = it.isFocused }.remembered(page, key), 16f / 9, onClick, onHold) { Glimpse(api, picture, clip, here && menus.open == null && a.asking == null, sprites, part, cover) }
}

/** Where someone's sparks are, for a scene or a performer. */
@Composable fun SparkRow(a: Alcova, api: Api, page: Page, places: List<SparkPlace>, /** The row is one scene's, which needn't be named */ cast: List<Cast>? = null, sprites: String? = null, length: Double? = null, edge: Dp = Edge) = LazyRow(Modifier.testTag("sparks"), contentPadding = PaddingValues(horizontal = edge, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
    items(places, { it.id }) { p ->
        val whose = cast.orEmpty().filter { it.id in p.performers }.joinToString { it.name }
        PlaceCard(a, api, page, "spark-${p.id}", if (cast == null) p.scene.title else sparks(p.sparks), if (cast == null) "${sparks(p.sparks)}  ·  ${time(p.seconds)}" else time(p.seconds) + if (whose.isEmpty()) "" else "  ·  $whose",
            if (cast == null) 210.dp else 180.dp, p.picture, p.clip, { a.go(Page.Play(p.scene.id, p.from)) }, null, sprites, (p.from / (length ?: 1.0)).toFloat(), p.scene.cover)
    }
}

/** Gives one. Undo stays beside it, so that the focus is never on something that goes away by itself. */
@Composable fun SparkPress(s: Sparks, had: Int, page: Page) { if (!s.can) return
    val n = had + s.more
    Press(if (n > 0) "Spark  ·  $n" else "Spark", { s.give(null) }, Modifier.remembered(page, "spark"), icon = Icons.BOLT)
    if (s.given > 0) Press("Undo", s::undo, Modifier.remembered(page, "unspark"))
}

/** A bolt that lights up for a moment, over the video. */
@Composable fun Flash(given: Int, icon: List<Stroked>, modifier: Modifier = Modifier) {
    val t = remember { Animatable(1f) }
    LaunchedEffect(given) { if (given > 0) { t.snapTo(0f); t.animateTo(1f, tween(750)) } }
    if (t.value < 1f) Box(modifier.size(120.dp).alpha(1f - t.value).scale(.8f + t.value * .5f).background(Brush.radialGradient(listOf(Ink.playSpark.copy(alpha = .55f), Color.Transparent)), CircleShape).testTag("flash"), Alignment.Center) { Drawn(icon, Modifier.size(64.dp), Color.White) }
}

/** Who it was for, and taking it back. ↑ goes here while it shows; otherwise the remote goes on with the video. */
@Composable fun Whose(api: Api, cast: List<Cast>, chosen: Long?, /** Which has the focus; the last is Undo */ at: Int?, problem: String?, modifier: Modifier = Modifier) = Column(modifier.clip(round(18)).background(Color(0xc0000000)).padding(horizontal = 16.dp, vertical = 12.dp).testTag("whose"), Arrangement.spacedBy(10.dp), Alignment.End) {
    Text(problem ?: if (at != null) cast.getOrNull(at)?.let { "For ${it.name}" } ?: "Take it back" else if (chosen != null) "For ${cast.firstOrNull { it.id == chosen }?.name}" else if (cast.isEmpty()) "↑ Undo" else "↑ Who was it for?", color = if (problem != null) Ink.playBad else Color.White, fontSize = 15.sp, maxLines = 1)
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        cast.forEachIndexed { i, c -> Box(Modifier.size(54.dp).border(3.dp, if (i == at) Color.White else if (c.id == chosen) Ink.playSpark else Color.Transparent, CircleShape).padding(5.dp).clip(CircleShape)) {
            if (c.picture != null) AsyncImage(api.picture(c.picture!!, 480), c.name, Modifier.fillMaxSize(), alignment = Alignment.TopCenter, contentScale = ContentScale.Crop) else Initials(c.name, 16)
        } }
        Text("Undo", Modifier.clip(round(12)).background(if (at == cast.size) Color.White else Color(0x33ffffff)).padding(horizontal = 16.dp, vertical = 9.dp), color = if (at == cast.size) Color.Black else Color.White, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
    }
}

/** Where sparks are on the line of the player: a bolt, and a glow that grows with their number. */
@Composable fun Bolts(places: List<SparkPlace>, length: Double, wide: Dp) { for (p in places) {
    val x = wide * (p.seconds / length).toFloat().coerceIn(0f, 1f); val n = p.sparks.coerceAtMost(5); val glow = (34 + 12 * n).dp
    Box(Modifier.offset(x = x - glow / 2).width(glow).height(16.dp).alpha(.25f + .12f * n).background(Brush.horizontalGradient(listOf(Color.Transparent, Ink.playSpark, Color.Transparent))))
    Drawn(Icons.BOLT_FULL, Modifier.offset(x = x - 12.dp, y = (-17).dp).requiredSize(24.dp), Ink.playSpark)
} }

/** What holding a button does during a video. */
@OptIn(ExperimentalLayoutApi::class)
@Composable fun Shortcuts(a: Alcova, page: Page) { val menus = LocalMenus.current
    Dim("While a video plays, holding a button of the remote can do something of its own.")
    FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) { for (h in Held.entries) {
        val now = a.holds.getValue(h)
        Press("Hold ${h.button}: ${now.says}", { menus.open = Menu("Holding ${h.button} during a video", Hold.entries.map { o -> Option(o.says, o == now) { a.hold(h, o) } }) }, Modifier.remembered(page, "hold-${h.name}"))
    } }
}
