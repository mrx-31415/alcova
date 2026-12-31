package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed as cells
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.itemsIndexed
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
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ClickableSurfaceDefaults
import androidx.tv.material3.Surface
import androidx.tv.material3.Text
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Me
import io.github.mrx31415.alcova.core.SceneTime
import io.github.mrx31415.alcova.core.ScreenBlock
import io.github.mrx31415.alcova.core.ScreenThing
import io.github.mrx31415.alcova.core.asScene
import io.github.mrx31415.alcova.core.opens
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.core.value
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Name
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.round
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonPrimitive

/** A plugin's page where someone chooses: what they chose on the left, what comes of it beside that. */
@Composable fun ScreenPage(a: Alcova, api: Api, page: Page.Screen) {
    val s = page.now; val shown = s.shown; val menus = LocalMenus.current
    shown?.main?.firstNotNullOfOrNull { it as? ScreenBlock.Compare }?.let { return ComparePart(a, api, page, remember(it.kind) { s.matching(it.kind) }, shown.name) }
    val controls = shown?.controls.orEmpty().filter { it !is ScreenBlock.Unknown && (it !is ScreenBlock.Chosen || it.times.isNotEmpty()) }
    val me = remember { FocusRequester() }; val grid = rememberLazyGridState()
    var held by remember { mutableStateOf(false) }; var seen by remember { mutableIntStateOf(s.turn) }
    /** The answer to what was pressed is something else to look at, from its beginning. */
    var top by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(s.turn) {
        if (s.turn == seen) return@LaunchedEffect
        seen = s.turn; val to = top; top = null; grid.scrollToItem(0)
        if (to != null) { page.focus = to; page.returning++ }
    }
    // What had the focus may be gone with the answer, or nothing that could have it at first is there.
    LaunchedEffect(shown) { if (shown != null) { delay(400); if (!held && menus.open == null) runCatching { me.requestFocus() } } }
    Column(Modifier.fillMaxSize().padding(top = 32.dp).focusRequester(me).onFocusChanged { held = it.hasFocus }.focusGroup().testTag("screen"), Arrangement.spacedBy(6.dp)) {
        Column(Modifier.padding(horizontal = Edge)) {
            Title(shown?.name ?: s.of.name)
            shown?.about?.ifEmpty { null }?.let { Dim(it, lines = 2) }
            s.problem?.let { Row(Modifier.padding(vertical = 8.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) { Text("$it.", color = Ink.bad); Press("Try again", s::again, Modifier.remembered(page, "again")) } }
        }
        Row(Modifier.fillMaxSize()) {
            if (controls.isNotEmpty()) LazyColumn(Modifier.width(272.dp).testTag("controls"), contentPadding = PaddingValues(start = Edge, top = 12.dp, bottom = Edge), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for (b in controls) when (b) {
                    is ScreenBlock.Choice -> item(b.id) { Chooses(b.title, b.now, Modifier.remembered(page, b.id)) { menus.open = Menu(b.title, b.of.map { o -> Option(o, o == b.now) { s.set(b.value, JsonPrimitive(o)) } }) } }
                    is ScreenBlock.Filter -> item(b.id) { Chooses(b.title, b.now?.name ?: "All scenes", Modifier.remembered(page, b.id)) {
                        val all = listOfNotNull(b.now?.takeIf { n -> s.saved.none { it.name == n.name } }) + s.saved
                        menus.open = Menu(if (all.isEmpty()) "${b.title}. Filters you save on the Scenes page in a browser are here too" else b.title, listOf(Option("All scenes", b.now == null) { s.set(b.value, null) }) + all.map { f -> Option(f.name, f.name == b.now?.name) { s.set(b.value, f.value()) } })
                    } }
                    is ScreenBlock.Chosen -> {
                        item(b.id) { Column(Modifier.padding(top = 6.dp)) { Heading(b.title); Dim("OK takes one out") } }
                        itemsIndexed(b.times, { i, _ -> "${b.id}-$i" }) { i, t -> Surface({ s.press(b.id, t.time) }, Modifier.fillMaxWidth().semantics { contentDescription = "Take out ${t.title} at ${time(t.at)}" }.remembered(page, "${b.id}-$i"), shape = ClickableSurfaceDefaults.shape(round(12)), scale = ClickableSurfaceDefaults.scale(focusedScale = 1f),
                            colors = ClickableSurfaceDefaults.colors(containerColor = Ink.panel, contentColor = Ink.text, focusedContainerColor = Ink.accent, focusedContentColor = Ink.on)) {
                            Row(Modifier.padding(5.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                                AsyncImage(api.at(t.picture).toString(), null, Modifier.width(88.dp).aspectRatio(16f / 9).clip(round(8)).background(Ink.up), contentScale = ContentScale.Crop)
                                Column { Text(t.title, fontSize = 13.sp, lineHeight = 16.sp, maxLines = 2, overflow = TextOverflow.Ellipsis); Text(t.problem ?: (time(t.at) + (t.to?.let { "–${time(it)}" } ?: "")), fontSize = 12.sp, lineHeight = 15.sp, maxLines = 2, overflow = TextOverflow.Ellipsis) }
                            }
                        } }
                    }
                    else -> {}
                }
            }
            val wide = if (controls.isEmpty()) 4 else 3; val whole: androidx.compose.foundation.lazy.grid.LazyGridItemSpanScope.() -> GridItemSpan = { GridItemSpan(maxLineSpan) }
            LazyVerticalGrid(GridCells.Fixed(wide), Modifier.weight(1f).testTag("results"), grid, contentPadding = PaddingValues(start = if (controls.isEmpty()) Edge else 24.dp, end = Edge, top = 12.dp, bottom = Edge), horizontalArrangement = Arrangement.spacedBy(18.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
                val lead = shown?.main?.firstOrNull { it is ScreenBlock.Many }?.id
                for (b in shown?.main.orEmpty()) when (b) {
                    is ScreenBlock.Text -> item(b.id, whole) { Text(b.text, fontSize = 16.sp, lineHeight = 23.sp) }
                    is ScreenBlock.Many -> {
                        val problem = b.problem
                        if (problem != null) item("${b.id}-problem", whole) { Text("$problem.".replace("..", "."), color = Ink.bad) }
                        else if (b.things.isEmpty() && !b.id.startsWith("start")) item("${b.id}-none", whole) { Dim("Nothing fits. Choose something else, or fewer conditions.") }
                        if (b.things.isNotEmpty() && b.actions.isNotEmpty()) item("${b.id}-hint", whole) { Dim("Hold OK on a picture for “${b.actions.joinToString("” and “") { it.name }}”") }
                        // By their place, so that the focus stays where it is when others come there.
                        cells(b.things, { i, _ -> "${b.id}-$i" }) { i, t ->
                            LaunchedEffect(i, b.things.size) { if (i >= b.things.size - 2 * wide) s.more(b) }
                            val at = Modifier.remembered(page, "${b.id}-$i", b.id == lead && i == 0); val open = { a.go(Page.Scene(t.scene.asScene())) }
                            Box { if (t.at == null) SceneCard(api, t.scene, at, { open() })
                            else Moment(api, t, at, { open(); a.go(Page.Play(t.scene.id, t.at!!)) }) {
                                menus.open = Menu("${t.scene.title}  ·  ${time(t.at!!)}", b.actions.mapIndexed { n, x -> Option(x.name) { top = "${b.id}-0"; s.press(b.id, SceneTime(t.scene.id, t.at!!), n) } } + Option("Open the scene") { open() })
                            } }
                        }
                    }
                    else -> {}
                }
            }
        }
    }
}

/** A choice with what it is now. OK shows the others. */
@Composable private fun Chooses(title: String, now: String, modifier: Modifier, onClick: () -> Unit) = Surface(onClick, modifier.fillMaxWidth(), shape = ClickableSurfaceDefaults.shape(round(12)), scale = ClickableSurfaceDefaults.scale(focusedScale = 1f),
    colors = ClickableSurfaceDefaults.colors(containerColor = Ink.panel, contentColor = Ink.text, focusedContainerColor = Ink.accent, focusedContentColor = Ink.on)) {
    Column(Modifier.padding(horizontal = 14.dp, vertical = 8.dp)) { Text(title, fontSize = 12.5.sp, lineHeight = 16.sp, maxLines = 1); Text(now, style = Name, fontSize = 16.sp, lineHeight = 20.sp, maxLines = 1, overflow = TextOverflow.Ellipsis) }
}

/** A moment a plugin's page shows. The picture is of that time, or else the scene's cover. */
@Composable private fun Moment(api: Api, t: ScreenThing, modifier: Modifier, onClick: () -> Unit, onHold: () -> Unit) {
    var gone by remember(t.picture) { mutableStateOf(t.picture == null) }
    PictureCard(t.scene.title, listOfNotNull(time(t.at ?: 0.0), t.scene.performers.take(3).joinToString { it.name }.ifEmpty { null }).joinToString("  ·  "), modifier, 16f / 9, onClick, onHold) {
        if (!gone) AsyncImage(api.at(t.picture!!).toString(), null, Modifier.fillMaxSize(), onError = { gone = true }, contentScale = ContentScale.Crop)
        else t.scene.cover?.let { AsyncImage(api.picture(it, 480), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
    }
}

/** What plugins offer to do with something here, or null if nothing. */
fun offered(a: Alcova, place: String, title: String, at: () -> SceneTime): Menu? {
    val all = a.me?.offers(place).orEmpty()
    return if (all.isEmpty()) null else Menu(title, all.map { (s, o) -> Option(o.name) { a.screen(s, o.opens(at())) } })
}
/** What holding OK does, in words. */
fun holding(me: Me?, place: String) = me?.offers(place).orEmpty().let { l -> if (l.isEmpty()) null else "Hold OK: " + if (l.size > 1) "more to do" else l[0].second.name }
