package io.github.mrx31415.alcova.phone

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AssistChip
import androidx.compose.material3.FilterChip
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Mine
import io.github.mrx31415.alcova.core.PeopleQuery
import io.github.mrx31415.alcova.core.Performer
import io.github.mrx31415.alcova.core.asScene
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.Wash
import kotlin.math.abs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.serialization.json.put
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/** Stars to tap or go along with a finger, half a star at a time, and a heart. The same rating again takes it away. */
@Composable fun MyStars(api: Api, kind: String, id: Long, my: Mine, changed: (Mine) -> Unit) {
    val scope = rememberCoroutineScope(); val view = LocalView.current; var over by remember { mutableStateOf<Int?>(null) }; var problem by remember(id) { mutableStateOf<String?>(null) }
    val now by rememberUpdatedState(my); val tell by rememberUpdatedState(changed)
    fun send(new: Mine, what: suspend () -> Unit) { val old = now; tell(new); view.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK); scope.launch { try { what(); problem = null } catch (e: CancellationException) { throw e } catch (e: Exception) { tell(old); problem = say(e) } } }
    fun put(r: Int?) = send(now.copy(rating = r)) { api.rate(kind, id, r) }
    val shown = over ?: my.rating ?: 0; val on = Ink.accent; val off = Ink.dim.copy(alpha = .45f)
    Column { Row(verticalAlignment = Alignment.CenterVertically) {
        val stars: @Composable (Color, Modifier) -> Unit = { c, m -> Row(m) { repeat(5) { Text("★", Modifier.width(36.dp), color = c, fontSize = 30.sp, textAlign = TextAlign.Center) } } }
        Box(Modifier.height(48.dp).pointerInput(id) { awaitEachGesture {
            val first = awaitFirstDown(); fun at(x: Float) = ((x / size.width) * 10 + .6f).toInt().coerceIn(1, 10) * 10
            over = at(first.position.x)
            try { while (true) { val c = awaitPointerEvent().changes.firstOrNull { it.id == first.id } ?: break; if (c.isConsumed) break; if (!c.pressed) { val r = over; c.consume(); put(if (r == now.rating) null else r); break }; if (abs(c.position.x - first.position.x) > viewConfiguration.touchSlop) c.consume(); over = at(c.position.x) } } finally { over = null }
        } }.clearAndSetSemantics { contentDescription = "My rating"; stateDescription = my.rating?.let { "${it / 10f} of 10" } ?: "Not rated"; progressBarRangeInfo = ProgressBarRangeInfo((my.rating ?: 0) / 10f, 0f..10f, 9); setProgress { put((it * 10).toInt().takeIf { r -> r > 0 }); true } }, Alignment.CenterStart) {
            stars(off, Modifier); stars(on, Modifier.drawWithContent { clipRect(right = size.width * shown / 100f) { this@drawWithContent.drawContent() } })
        }
        Text(if (shown > 0) "${"%.1f".format(java.util.Locale.ROOT, shown / 10f).removeSuffix(".0")}/10" else "–/10", Modifier.width(56.dp).padding(start = 8.dp), color = Ink.dim, fontSize = 14.sp)
        IconToggleButton(my.favorite, { v -> send(now.copy(favorite = v)) { api.like(kind, id, v) } }) { Text(if (my.favorite) "♥\uFE0E" else "♡\uFE0E", Modifier.semantics { contentDescription = "Favourite" }, color = if (my.favorite) Ink.accent else Ink.text, fontSize = 28.sp) }
    }; problem?.let { Text("$it.", color = Ink.bad, fontSize = 14.sp) } }
}
@Composable fun Face(api: Api, name: String, picture: String?, modifier: Modifier) = Box(modifier.clip(Round).background(Ink.panel), Alignment.Center) {
    if (picture != null) AsyncImage(api.picture(picture, 480), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop, alignment = Alignment.TopCenter)
    else Text(name.take(1), color = Ink.dim, fontSize = 32.sp, fontWeight = FontWeight.Bold)
}

private val CROWDS = listOf("Most scenes" to PeopleQuery(), "Favourites" to PeopleQuery(favorites = true), "My rating" to PeopleQuery("rating"), "Added last" to PeopleQuery("added"), "Name" to PeopleQuery("name"))
@Composable fun PeopleTab(a: Alcova, api: Api) = Column {
    LaunchedEffect(Unit) { if (a.people == null) a.people() }
    val c = a.people ?: return@Column
    LazyRow(contentPadding = PaddingValues(horizontal = Side, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) { items(CROWDS) { (label, q) -> FilterChip(c.query == q, { a.people(q) }, { Text(label) }) } }
    c.problem?.let { Trouble(it, c::more) }
    if (c.total == 0) Dim(if (c.query.favorites) "Performers you give a heart are here." else "No performers yet.", Modifier.padding(Side))
    key(c) { LazyVerticalGrid(GridCells.Adaptive(108.dp), Modifier.testTag("people"), contentPadding = PaddingValues(start = Side, end = Side, top = 6.dp, bottom = 32.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        items(c.all.size, { c.all[it].id }) { i -> val p = c.all[i]; LaunchedEffect(i) { if (i > c.all.size - 24) c.more() }
            Column(Modifier.clip(Round).clickable(onClickLabel = "Open") { a.person(p.id, p.name) }) { Face(api, p.name, p.picture, Modifier.fillMaxWidth().aspectRatio(2f / 3)); Text(p.name, Modifier.padding(top = 6.dp), fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis); Dim((if (p.my.favorite) "♥\uFE0E " else "") + count(p.scenes), lines = 1) }
        }
    } }
}

@Composable fun PersonPage(a: Alcova, api: Api, page: Page.Some, id: Long) {
    var p by remember { mutableStateOf<Performer?>(null) }; var problem by remember { mutableStateOf<String?>(null) }; var tries by remember { mutableIntStateOf(0) }
    LaunchedEffect(tries) { try { p = api.get("/performers/$id"); problem = null } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } }
    Box { Wash(a, api, p?.picture); Over(page.title, { a.back() }) { Grid(a, page.list, api, "No scenes", { a.go(Page.Scene(it.asScene())) }) { Column(Modifier.padding(bottom = 6.dp), Arrangement.spacedBy(12.dp)) {
        problem?.let { Text("$it.", color = Ink.bad); Press("Try again", { tries++ }) }
        val x = p
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Face(api, page.title, x?.picture, Modifier.width(140.dp).aspectRatio(2f / 3))
            if (x != null) Column(Modifier.weight(1f), Arrangement.spacedBy(8.dp)) {
                Text(x.name, fontSize = 24.sp, lineHeight = 28.sp, fontWeight = FontWeight.Bold); x.disambiguation?.let { Dim(it) }
                if (x.aliases.isNotEmpty()) Dim("Also " + x.aliases.take(5).joinToString() + if (x.aliases.size > 5) " and ${x.aliases.size - 5} more" else "", lines = 4)
                Text(listOfNotNull(x.age?.let { if (x.died != null) "$it at death" else "$it years" }, x.land, count(x.scenes)).joinToString("  ·  "), fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium)
            }
        }
        if (x != null) {
            MyStars(api, "performer", id, x.my) { m -> p = p?.copy(my = m) }
            val facts = remember(x) { x.facts() }
            if (facts.isNotEmpty()) FlowRow(Modifier.fillMaxWidth().clip(Round).background(Ink.panel.copy(alpha = .8f)).padding(14.dp), Arrangement.spacedBy(20.dp), Arrangement.spacedBy(10.dp)) { for ((k, v) in facts) Column { Dim(k); Text(v, fontSize = 15.sp, fontWeight = FontWeight.Medium) } }
            x.details?.let { Passage(it) }
            val links = remember(x) { x.links.mapNotNull { u -> u.toHttpUrlOrNull()?.let { it.host.removePrefix("www.") to u } }.distinctBy { it.first } }; val open = LocalUriHandler.current
            if (links.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { for ((h, u) in links) AssistChip({ runCatching { open.openUri(u) } }, { Text(h) }) }
        }
        Heading("Scenes" + (page.list.total?.let { "  %,d".format(it) } ?: ""), Modifier.padding(top = 6.dp))
    } } } }
}
/** Text that may go on for a while. */
@Composable fun Passage(text: String) { var all by rememberSaveable { mutableStateOf(false) }; var cut by remember { mutableStateOf(false) }
    Column { Text(text, fontSize = 15.sp, lineHeight = 22.sp, maxLines = if (all) Int.MAX_VALUE else 6, overflow = TextOverflow.Ellipsis, onTextLayout = { if (!all) cut = it.hasVisualOverflow }); if (cut || all) TextButton({ all = !all }, contentPadding = PaddingValues(0.dp)) { Text(if (all) "Show less" else "Read more") } }
}
