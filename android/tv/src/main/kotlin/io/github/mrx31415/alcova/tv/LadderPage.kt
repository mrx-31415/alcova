package io.github.mrx31415.alcova.tv

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.BiasAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.key.key
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Met
import io.github.mrx31415.alcova.core.Mode
import io.github.mrx31415.alcova.core.Run
import io.github.mrx31415.alcova.core.Rung
import io.github.mrx31415.alcova.core.Show
import io.github.mrx31415.alcova.core.Sort
import io.github.mrx31415.alcova.core.Thing
import io.github.mrx31415.alcova.core.around
import io.github.mrx31415.alcova.core.listed
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Matching
import io.github.mrx31415.alcova.shared.Name
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Tight
import io.github.mrx31415.alcova.shared.Versus
import io.github.mrx31415.alcova.shared.round
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull

/** Green for won and red for lost, the same in every theme, as on the web. */
private val WON = Color(0xff4cc38a); private val LOST = Color(0xffe5686d); private val MEDALS = listOf(Color(0xfff2c14e), Color(0xffb9c4cf), Color(0xffcf8d5b))

/** To write with: enough to be read on a light theme too. */
@Composable private fun medal(place: Int) = MEDALS.getOrNull(place - 1)?.let { lerp(it, Ink.text, .35f) }

/** Where things are at this moment, also while they move. */
class Spots { private val all = HashMap<String, LayoutCoordinates>(); fun put(key: String, at: LayoutCoordinates) { all[key] = at }; fun remove(key: String) { all.remove(key) }; operator fun get(key: String) = all[key]?.takeIf { it.isAttached }?.boundsInRoot() }

// Beside the pair -----------------------------------------------------------------------------------

/** The ladder around the two that are asked about and the two just picked between. Who moved goes to their new place. */
@Composable fun Strip(api: Api, m: Matching, at: Spots) = Row(Modifier.fillMaxWidth().height(50.dp).testTag("strip"), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
    val l = m.ladder; val rungs = l?.rungs.orEmpty(); val asked = m.pair?.two?.let { listOf(it.left, it.right) }.orEmpty(); val went = m.moved.associateBy { it.id }
    Column(Modifier.width(92.dp)) { Text("Your ladder", fontSize = 14.sp, lineHeight = 18.sp, fontWeight = FontWeight.SemiBold, maxLines = 1); if (l != null) Dim("%,d of %,d".format(rungs.size, l.of), lines = 1) }
    if (rungs.isEmpty()) { Dim(if (l == null) "" else "Pick one, and both get their first place here"); return@Row }
    val steps = remember(l, asked, went.keys) { around(rungs.map { it.id }, asked + went.keys) }; val by = remember(l) { rungs.withIndex().associate { (i, r) -> r.id to i } }
    val list = rememberLazyListState(); LaunchedEffect(m.landed) { val i = steps.indexOfFirst { it.more == 0 && went[it.id]?.let { w -> w.by > 0 || w.first } == true }; if (i >= 0) list.animateScrollToItem(maxOf(0, i - 5)) }
    // It is only to look at: the focus stays with the pair.
    LazyRow(Modifier.weight(1f).focusProperties { canFocus = false }, list, horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically, userScrollEnabled = false) {
        items(steps, { if (it.more > 0) "more-${it.id}" else "${it.id}" }) { s ->
            if (s.more > 0) Dim("+${s.more}", Modifier.animateItem().width(36.dp)) else {
                val i = by.getValue(s.id); val r = rungs[i]; val w = went[s.id]; val here = s.id in asked
                DisposableEffect(s.id) { onDispose { at.remove("rung-${s.id}") } }
                Box(Modifier.animateItem(placementSpec = spring(.7f, 260f)).size(if (m.kind == "performer") 38.dp else 62.dp, 50.dp).onGloballyPositioned { at.put("rung-${s.id}", it) }.clip(round(8)).background(Ink.up).border(if (here) 2.dp else 0.dp, if (here) Ink.accent else Color.Transparent, round(8))) {
                    Face(api, r, m.kind, 14)
                    Text("${i + 1}", Modifier.align(Alignment.BottomStart).background(Color(0xb3000000), round(6)).padding(horizontal = 4.dp), color = Color.White, fontSize = 11.sp, lineHeight = 14.sp, fontWeight = FontWeight.Bold)
                    if (w != null && (w.first || w.by != 0)) Text(if (w.first) "New" else if (w.by > 0) "▲${w.by}" else "▼${-w.by}", Modifier.align(Alignment.TopEnd).background(Color(0xcc000000), round(6)).padding(horizontal = 3.dp), color = if (w.first || w.by > 0) WON else LOST, fontSize = 11.sp, lineHeight = 14.sp, fontWeight = FontWeight.Bold)
                }
            }
        }
    }
}

/** A picture on its way from the pair to its place on the ladder. */
class Flight(/** The pick it belongs to */ val n: Int, val id: Long, val picture: String, val from: Rect, val won: Boolean)
@Composable fun Flying(api: Api, m: Matching, f: Flight, to: () -> Rect?, done: (Rect?) -> Unit) {
    val up = remember { Animatable(0f) }; val go = remember { Animatable(0f) }; val d = LocalDensity.current; var goal by remember { mutableStateOf<Rect?>(null) }
    LaunchedEffect(Unit) {
        up.animateTo(1f, spring(.5f, 600f))
        // Without an answer from the server there is no place to go to.
        val there = withTimeoutOrNull(1800) { snapshotFlow { m.landed }.first { it >= f.n }; delay(60); while (to() == null) delay(30); true } != null
        goal = if (there) to() else null; go.animateTo(1f, tween(if (goal == null) 200 else 480, easing = FastOutSlowInEasing)); done(to().takeIf { goal != null })
    }
    Box(Modifier.size(with(d) { f.from.width.toDp() }, with(d) { f.from.height.toDp() }).graphicsLayer {
        transformOrigin = TransformOrigin(0f, 0f); val t = go.value; val lift = up.value * (if (f.won) 1.35f else 1f); val g = (if (t > 0) to() else null) ?: goal ?: f.from
        // A little arc on the way, and the size of its place at the end.
        val begin = if (f.won) 1 + (lift - 1).coerceAtLeast(0f) else 1f; val end = g.height / f.from.height; val s = begin + (end - begin) * t; scaleX = s; scaleY = s
        val x = f.from.center.x + (g.center.x - f.from.center.x) * t; val y = f.from.center.y + (g.center.y - f.from.center.y) * t - 60.dp.toPx() * 4 * t * (1 - t)
        translationX = x - size.width * s / 2; translationY = y - size.height * s / 2; alpha = if (goal == null) 1 - t else 1f
    }.clip(round(10)).background(Ink.up)) { AsyncImage(api.picture(f.picture, 480), null, Modifier.fillMaxSize(), contentScale = if (m.kind == "performer") ContentScale.Crop else ContentScale.Fit) }
}

@Composable private fun Face(api: Api, r: Rung, kind: String, letters: Int) = r.picture?.let { AsyncImage(api.picture(it, 480), null, Modifier.fillMaxSize().then(if (kind == "performer") Modifier else Modifier.padding(4.dp)), alignment = BiasAlignment(0f, -.6f), contentScale = if (kind == "performer") ContentScale.Crop else ContentScale.Fit) } ?: Initials(r.name, letters)

/** The latest results as dots, and an empty one for each pick that is missing until they have a place. */
@Composable private fun Dots(r: Rung, n: Int = 8) = Row(Modifier.semantics { contentDescription = r.record }, Arrangement.spacedBy(4.dp)) {
    for (x in r.last.takeLast(n)) Box(Modifier.size(7.dp).background(when (x) { 'w' -> WON; 'l' -> LOST; else -> Ink.dim }, CircleShape)); repeat(maxOf(0, Run.PLACED - r.picks)) { Box(Modifier.size(7.dp).border(1.5.dp, Ink.dim, CircleShape)) }
}
@Composable private fun Trophies(n: Int) { if (n > 0) Row(horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.CenterVertically) { Drawn(listOf(Stroked(PATHS.getValue(Mode.Cup))), Modifier.size(18.dp), Ink.third); if (n > 1) Text("$n", color = Ink.third, fontSize = 13.sp) } }
@Composable private fun Marks(r: Rung) { Trophies(r.cups); if (r.favorite) Drawn(HEART, Modifier.size(17.dp), Ink.accent); r.rating?.let { Text("★ %.1f".format(it / 10f), color = Ink.dim, fontSize = 14.sp, maxLines = 1) } }

// The whole ladder ----------------------------------------------------------------------------------

/** Everyone in order. Beside them the best three, or how the one with the focus did. */
@Composable fun Standing(a: Alcova, api: Api, page: Page, v: Versus, m: Matching) = Column(Modifier.fillMaxSize().padding(start = Edge, end = Edge, top = 26.dp).testTag("ladder"), Arrangement.spacedBy(10.dp)) {
    val menus = LocalMenus.current; val l = m.ladder; val rungs = l?.rungs.orEmpty(); val placed = rungs.count { it.picks >= Run.PLACED }; val of = maxOf(1, l?.of ?: 0)
    val shows = Show.entries.filter { it != Show.Cups || rungs.any { r -> r.cups > 0 } }; val list = remember(l, m.show, m.sort) { l?.listed(m.show, m.sort).orEmpty() }
    var on by remember { mutableStateOf<Long?>(null) }; val pills = remember { FocusRequester() }
    LaunchedEffect(Unit) { if (page.focus?.startsWith("rung-") != true) runCatching { pills.requestFocus() } }
    // Up here it is about all of them.
    Column(Modifier.onFocusChanged { if (it.hasFocus) on = null }, Arrangement.spacedBy(10.dp)) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) { Title("Your ladder"); Dim("%,d of %,d ${plural(m.kind)}  ·  %,d placed  ·  ${picks(m.picked)}".format(rungs.size, l?.of ?: 0, placed), lines = 1) }
            Press("Go on picking", { if (v.before == Versus.Place.Play) v.back() else v.play(Run.Open()) }, Modifier.remembered(page, "go"), strong = true)
            Press("Fill the ladder", { v.play(Run.Open(Mode.New)) }, Modifier.remembered(page, "fill"))
        }
        val come = remember { Animatable(0f) }; LaunchedEffect(Unit) { come.animateTo(1f, tween(900, easing = FastOutSlowInEasing)) }; val (up, third) = listOf(Ink.up, Ink.third)
        Canvas(Modifier.fillMaxWidth().height(8.dp).semantics { contentDescription = "$placed of $of placed" }) { val e = CornerRadius(size.height / 2); drawRoundRect(up, cornerRadius = e); drawRoundRect(third, size = Size(size.width * rungs.size / of * come.value, size.height), cornerRadius = e, alpha = .35f); drawRoundRect(third, size = Size(size.width * placed / of * come.value, size.height), cornerRadius = e) }
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) { Pills(shows.map { it.label }, shows.indexOf(m.show).coerceAtLeast(0), { m.show = shows[it] }, page, "only", me = pills) }
            Press("Sort: ${m.sort.label}", { menus.open = Menu("Sort by", Sort.entries.map { s -> Option(s.label, s == m.sort) { m.sort = s } }) }, Modifier.remembered(page, "sort"))
        }
    }
    Row(Modifier.fillMaxWidth().weight(1f), Arrangement.spacedBy(28.dp)) {
        Box(Modifier.width(316.dp).fillMaxHeight().padding(bottom = 22.dp)) {
            val who = on?.let { id -> rungs.indexOfFirst { it.id == id } }?.takeIf { it >= 0 }
            if (who == null) Podium(api, rungs.take(3), m.kind) else Record(api, m, who + 1, rungs[who])
        }
        if (list.isEmpty()) Box(Modifier.weight(1f).fillMaxHeight(), Alignment.Center) { Dim(if (rungs.isEmpty()) "Nobody is on it yet. Pick a few times, and they come up here." else "Nobody fits.") }
        else LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(top = 4.dp, bottom = Edge), verticalArrangement = Arrangement.spacedBy(4.dp)) { items(list, { it.second.id }) { (i, r) ->
            Wide({ menus.open = Menu("#$i  ${r.name}", listOfNotNull(Option(if (m.kind == "performer") "Open the page" else "Show the scenes") { a.open(Thing(m.kind, r.id, r.name)) }, m.world?.takeIf { it.all.size > 1 }?.let { w -> Option("Climb: find the right place") { v.play(Run.climb(w, r.id)) } })) },
                Modifier.remembered(page, "rung-${r.id}").onFocusChanged { if (it.isFocused) on = r.id }, side = 0.dp) {
                Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 5.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                    Text("$i", Modifier.width(42.dp), color = medal(i) ?: Ink.dim, style = Tight, fontSize = if (i < 4) 27.sp else 19.sp, maxLines = 1)
                    Box(Modifier.size(if (m.kind == "performer") 38.dp else 68.dp, 48.dp).clip(round(9)).background(Ink.up)) { Face(api, r, m.kind, 14) }
                    Column(Modifier.weight(1f), Arrangement.spacedBy(5.dp)) { Text(r.name, style = Name, fontSize = 17.sp, lineHeight = 21.sp, maxLines = 1, overflow = TextOverflow.Ellipsis); Dots(r) }
                    Marks(r)
                }
            }
        } }
    }
}

/** The best three, the first in the middle and highest. They rise one after another. */
@Composable private fun Podium(api: Api, top: List<Rung>, kind: String) = Row(Modifier.fillMaxSize().testTag("podium"), Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.Bottom) {
    for (i in listOf(1, 0, 2)) { val r = top.getOrNull(i); if (r == null) { Spacer(Modifier.weight(1f)); continue }
        key(r.id) {
            val rise = remember { Animatable(0f) }; LaunchedEffect(Unit) { delay(i * 90L); rise.animateTo(1f, spring(.6f, 220f)) }; val medal = MEDALS[i]
            Column(Modifier.weight(if (i == 0) 1.25f else 1f).graphicsLayer { alpha = rise.value.coerceIn(0f, 1f); translationY = (1 - rise.value) * 60.dp.toPx() }, Arrangement.spacedBy(5.dp), Alignment.CenterHorizontally) {
                if (i == 0) Drawn(listOf(Stroked(PATHS.getValue(Mode.Crown))), Modifier.size(32.dp), medal(1) ?: medal)
                Box(Modifier.fillMaxWidth(if (i == 0) 1f else .92f).drawBehind { if (i == 0) drawCircle(Brush.radialGradient(listOf(medal.copy(alpha = .45f), Color.Transparent), radius = size.height * .85f), size.height * .85f) }.aspectRatio(if (kind == "performer") .75f else 1.5f).clip(round(14)).background(Ink.up).border(if (i == 0) 4.dp else 3.dp, medal, round(14))) { Face(api, r, kind, 26) }
                Text(r.name, style = Name, fontSize = if (i == 0) 16.sp else 14.sp, lineHeight = 19.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Dots(r, 5); Trophies(r.cups)
                Box(Modifier.fillMaxWidth().height(listOf(66, 46, 32)[i].dp).background(Brush.verticalGradient(listOf(medal, lerp(medal, Ink.bg, .55f))), RoundedCornerShape(topStart = 10.dp, topEnd = 10.dp)), Alignment.Center) { Text("${i + 1}", color = Color(0xff14161a), style = Tight, fontSize = if (i == 0) 32.sp else 21.sp) }
            }
        }
    }
}

/** How one did: in all, and against those they met most clearly. */
@Composable private fun Record(api: Api, m: Matching, place: Int, r: Rung) = Column(Modifier.fillMaxSize().testTag("record"), Arrangement.spacedBy(7.dp)) {
    var met by remember { mutableStateOf<Pair<Long, List<Met>?>?>(null) }
    // Not for each one that is only passed. What was there stays until the next is known.
    LaunchedEffect(r, m.ladder) { delay(180); met = r.id to m.record(r.id) }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp)) {
        Box(Modifier.size(if (m.kind == "performer") 112.dp else 150.dp, if (m.kind == "performer") 150.dp else 100.dp).clip(round(14)).background(Ink.up).then(MEDALS.getOrNull(place - 1)?.let { Modifier.border(3.dp, it, round(14)) } ?: Modifier)) { Face(api, r, m.kind, 30) }
        Column(Modifier.weight(1f), Arrangement.spacedBy(6.dp)) {
            Text("#$place", color = medal(place) ?: Ink.third, style = Tight, fontSize = 38.sp, lineHeight = 40.sp); Text(r.name, style = Name, fontSize = 18.sp, lineHeight = 21.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) { Marks(r) }
        }
    }
    Canvas(Modifier.fillMaxWidth().height(8.dp).clip(CircleShape)) { val n = maxOf(1, r.picks).toFloat(); drawRect(Ink.dim); drawRect(WON, size = Size(size.width * r.won / n, size.height)); val w = size.width * r.lost / n; drawRect(LOST, Offset(size.width - w, 0f), Size(w, size.height)) }
    Dim(r.record + if (r.picks < Run.PLACED) "  ·  ${Run.PLACED - r.picks} more for a place" else "", lines = 1)
    val l = met?.takeIf { it.first == r.id }?.second.orEmpty()
    for (x in l.take(4)) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Box(Modifier.size(if (m.kind == "performer") 22.dp else 42.dp, 28.dp).clip(round(6)).background(Ink.up)) { x.picture?.let { AsyncImage(api.picture(it, 480), null, Modifier.fillMaxSize(), contentScale = if (m.kind == "performer") ContentScale.Crop else ContentScale.Fit) } ?: Initials(x.name, 11) }
        Text(x.name, Modifier.weight(1f), fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis); Text("${x.won}–${x.lost}" + if (x.same > 0) "  ·  ${x.same} same" else "", color = if (x.won > x.lost) WON else if (x.won < x.lost) LOST else Ink.dim, fontSize = 15.sp, fontWeight = FontWeight.Bold)
    }
    if (l.size > 4) Dim("and ${l.size - 4} more")
}
