package io.github.mrx31415.alcova.tv

import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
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
import io.github.mrx31415.alcova.core.Among
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Mode
import io.github.mrx31415.alcova.core.PairSide
import io.github.mrx31415.alcova.core.Round as Minute
import io.github.mrx31415.alcova.core.Run
import io.github.mrx31415.alcova.core.Says
import io.github.mrx31415.alcova.core.World
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Clips
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Matching
import io.github.mrx31415.alcova.shared.Name
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.Tight
import io.github.mrx31415.alcova.shared.Versus
import io.github.mrx31415.alcova.shared.ready
import io.github.mrx31415.alcova.shared.round
import kotlin.math.PI
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Two to choose between: what is compared and how, then one pair after another, and the ladder that comes of it. */
@Composable fun ComparePage(a: Alcova, api: Api, page: Page.Compare) {
    val v = page.now; val m = v.now
    BackHandler(v.place != Versus.Place.Start) { v.back() }
    if (m == null) Column(Modifier.fillMaxSize().padding(Edge), Arrangement.spacedBy(16.dp)) { Title(v.name); v.problem?.let { Text("$it.", color = Ink.bad); Press("Try again", v::look, Modifier.remembered(page, "again", true)) } }
    else key(v.place) {
        // Back to the ways to choose goes to the one that was used last.
        if (v.place == Versus.Place.Start) remember { if (page.focus != null && page.focus?.substringBefore('-') !in listOf("way", "who", "ladder", "kind")) page.focus = "way-${m.run.mode.name}"; page.wanted = page.focus; 0 }
        when (v.place) { Versus.Place.Start -> Ways(a, page, v, m); Versus.Place.Play -> Playing(a, api, page, v, m); Versus.Place.Ladder -> Standing(a, api, page, v, m) } }
}

/** Has the focus as soon as it is there. */
@Composable internal fun Modifier.now(): Modifier { val me = remember { FocusRequester() }; LaunchedEffect(Unit) { runCatching { me.requestFocus() } }; return focusRequester(me) }

// How to choose ------------------------------------------------------------------------------------

internal val PATHS = mapOf(
    Mode.Mixed to "M3.5 7H7l9.5 10h4M3.5 17H7l2.8-3M13.7 9.9 16.5 7h4M17.8 4.2 20.6 7l-2.8 2.8M17.8 14.2l2.8 2.8-2.8 2.8", Mode.New to "M11 4.5l1.9 5.1 5.1 1.9-5.1 1.9L11 18.5l-1.9-5.1L4 11.5l5.1-1.9zM18.5 3.5v4M16.5 5.5h4M19 16.5v4M17 18.5h4",
    Mode.Quick to "M13 3 5.5 13.5H11L10 21l8-11h-5.5z", Mode.Climb to "M3.5 20h4.5v-4.5h4.5V11H17V6.5h3.5M4 11.5l6.5-6.5M6.5 4.5h4.2v4.2", Mode.Crown to "M4 17.5 3 7.5l5 4 4-6.5 4 6.5 5-4-1 10zM4.5 20.5h15",
    Mode.Cup to "M7.5 4h9v5.5a4.5 4.5 0 0 1-9 0zM7.5 5.5H4v1.8a3.5 3.5 0 0 0 3.5 3.5M16.5 5.5H20v1.8a3.5 3.5 0 0 1-3.5 3.5M12 14v3.5M8.5 20.5h7M9.5 20.5l.5-3h4l.5 3")
@Composable private fun Ways(a: Alcova, page: Page, v: Versus, m: Matching) = Column(Modifier.fillMaxSize().padding(horizontal = Edge, vertical = 30.dp).testTag("ways"), Arrangement.spacedBy(16.dp)) {
    val menus = LocalMenus.current; val w = m.world; val l = m.ladder; val many = plural(m.kind)
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(24.dp), Alignment.CenterVertically) {
        Title(v.name)
        Box(Modifier.weight(1f)) { if (v.kinds.size > 1) Pills(v.kinds.map { it.second }, v.kinds.indexOfFirst { it.first == m.kind }.coerceAtLeast(0), { v.turn(v.kinds[it].first) }, page, "kind") }
        Dim(listOfNotNull(picks(m.picked), l?.takeIf { it.of > 0 }?.let { "%,d of %,d on the ladder".format(it.rungs.size, it.of) }).joinToString("  ·  "))
    }
    m.problem?.let { Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) { Text("$it.", color = Ink.bad); Press("Try again", m::again, Modifier.remembered(page, "again")) } }
    val go = { mode: Mode -> begin(mode, w, m, menus) { v.play(it) } }
    for (row in Mode.entries.chunked(3)) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp)) { for (mode in row)
        Tile(mode.label, if (mode == Mode.Quick && m.high > 0) "Your best is %,d points".format(m.high) else mode.about, listOf(Stroked(PATHS.getValue(mode))), { go(mode) }, Modifier.weight(1f).remembered(page, "way-${mode.name}", mode == Mode.Mixed)) }
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        Press("Who comes up: ${m.among.say()}", { who(a, m, menus) }, Modifier.remembered(page, "who"), strong = m.among != Among())
        if (l != null && l.rungs.isNotEmpty()) Press("Ladder", v::ladder, Modifier.remembered(page, "ladder"))
        w?.let { Dim("%,d $many can come up".format(it.all.size)) }
    }
}
internal fun plural(kind: String) = when (kind) { "performer" -> "performers"; "studio" -> "studios"; else -> "tags" }
internal fun picks(n: Int) = if (n == 1) "1 pick" else "%,d picks".format(n)

/** Starts a mode, after asking what it needs to know. */
private fun begin(mode: Mode, w: World?, m: Matching, menus: Menus, go: (Run) -> Unit) {
    if (mode == Mode.Mixed || mode == Mode.New || mode == Mode.Quick) return go(Run.Open(mode))
    if (w == null) return
    val place = w.ladder.withIndex().associate { (i, r) -> r.id to i + 1 }
    fun says(id: Long) = w.by[id]?.let { "${it.name}  ·  " + (place[id]?.let { p -> "#$p" } ?: "new") } ?: ""
    val few = { menus.open = Menu("There are too few ${plural(m.kind)} for this. Let more come up", listOf(Option("OK") {})) }
    when (mode) {
        // Who has no sure place yet and is likely known comes first.
        Mode.Climb -> { val all = w.slots(200).sortedBy { minOf(w.picks(it), Run.PLACED) }; if (all.size < 2) few() else menus.open = Menu("Who climbs?", all.map { id -> Option(says(id)) { go(Run.climb(w, id)) } }) }
        Mode.Crown -> { val all = w.order(); if (all.size < 2) few() else menus.open = Menu("Who has the crown at first?", all.take(100).map { id -> Option(says(id)) { go(Run.crown(w, id)) } }) }
        else -> if (w.fits.isEmpty()) few() else menus.open = Menu("How many take part?", w.fits.flatMap { n -> listOf(Option("$n  ·  your best") { go(Run.cup(w, n)) }, Option("$n  ·  anyone") { go(Run.cup(w, n, System.currentTimeMillis())) }) })
    }
}

/** Out of whom they come: a list of what can be said about that, each with a list of its own. */
private fun who(a: Alcova, m: Matching, menus: Menus) {
    val now = m.among; fun set(x: Among) = m.from(x)
    fun <T> ask(title: String, of: List<Pair<T, String>>, at: T, put: (T) -> Among) = Option("$title: ${of.firstOrNull { it.first == at }?.second ?: ""}") { menus.open = Menu(title, of.map { (x, name) -> Option(name, x == at) { set(put(x)) } }) }
    menus.open = Menu("Who comes up, in every mode", listOfNotNull(
        ask("Show", Among.Base.entries.map { it to it.label }, now.base) { now.copy(base = it) },
        if (m.kind == "performer") ask("Gender", listOf("" to "Any") + Among.GENDERS.toList(), now.gender) { now.copy(gender = it) } else null,
        ask("Scenes", listOf(1 to "Any number", 3 to "3 or more", 10 to "10 or more", 25 to "25 or more"), now.scenes) { now.copy(scenes = it) },
        if (m.kind == "performer" && (a.peopleFilters.isNotEmpty() || now.name != null)) ask("Filter", listOf<Pair<String?, String>>(null to "None") + a.peopleFilters.map { it.first to it.first }, now.name) { n -> now.copy(name = n, filter = a.peopleFilters.firstOrNull { it.first == n }?.second) } else null,
        if (now != Among()) Option("Everyone again") { set(Among()) } else null), 0)
}

// One pair after another ---------------------------------------------------------------------------

/** Left and right pick at once, and up says that both are the same. The rest is below. */
@Composable private fun Playing(a: Alcova, api: Api, page: Page, v: Versus, m: Matching) {
    val menus = LocalMenus.current; val p = m.pair; val run = m.run; val round = m.round; val context = LocalContext.current; val dp = LocalDensity.current.density
    val juice = remember { Juice(dp, Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f) }
    val at = remember { Spots() }; val pair = remember { FocusRequester() }; val below = remember { FocusRequester() }
    var held by remember { mutableStateOf(false) }; var lit by remember { mutableStateOf(emptySet<Long>()) }; var fly by remember { mutableStateOf(emptyList<Flight>()) }
    val later = rememberCoroutineScope(); val whole = { at["page"] ?: Rect.Zero }; val seen = remember { m.cheer }
    LaunchedEffect(m.cheer) { val c = m.cheer; if (c != null && c !== seen && c.confetti) juice.confetti(whole().let { Offset(it.center.x, it.height * .4f) }) }
    // The clock stops for whatever is over the page.
    LaunchedEffect(menus.open == null, a.asking == null) { if (a.asking != null) m.stop() }
    /** Sparks from who was asked about to their slots, which then light up, and burst when that gives them a place. */
    fun give(says: Says) {
        val two = m.pair?.two ?: return; val w = m.world; if (!m.give(says) || says == Says.Later) return
        val ids = listOf(two.left to "left", two.right to "right"); val bar = at["bar"] ?: return
        // Their pictures wait until the ladder says where they belong, and fly there.
        if (!juice.still) fly = (fly + listOf(two.left, two.right).mapNotNull { id -> at["face-$id"]?.let { Flight(m.given, id, m.world?.by?.get(id)?.picture ?: return@let null, it, says == Says.Tie || (says == Says.Left) == (id == two.left)) } }).takeLast(6)
        for ((id, side) in ids) { val i = m.slots.indexOf(id); val from = at[side]?.center ?: continue; if (m.round == null && m.run.mode != Mode.New && i >= 0) juice.sparks(from, slot(bar, i, m.slots.size).center) }
        later.launch {
            // The slots light up when the sparks are there.
            if (!juice.still) delay(480)
            lit = ids.mapTo(HashSet()) { it.first }
            if (w != null && m.round == null && m.run.mode != Mode.New) for ((id, _) in ids) if (w.picks(id) == Run.PLACED - 1) m.slots.indexOf(id).takeIf { it >= 0 }?.let { juice.burst(slot(bar, it, m.slots.size).center) }
        }
    }
    LaunchedEffect(lit) { if (lit.isNotEmpty()) { delay(700); lit = emptySet() } }
    LaunchedEffect(m.coming) { ready(context, api, m.coming) }
    Box(Modifier.fillMaxSize().onGloballyPositioned { at.put("page", it) }.testTag("compare")) {
        Glow(m.chosen, round?.takeIf { !it.done }?.times ?: 1)
        if (p == null && !m.loading && m.problem == null) Ended(a, api, page, v, m)
        else Column(Modifier.fillMaxSize().padding(horizontal = Edge, vertical = 20.dp), Arrangement.spacedBy(9.dp)) {
            Head(m)
            if (round != null) Clock(m, round) else Slots(m, lit, Modifier.onGloballyPositioned { at.put("bar", it) })
            Row(Modifier.fillMaxWidth().weight(1f).focusRequester(pair).onFocusChanged { held = it.isFocused }.focusProperties { down = below }.onKeyEvent { e ->
                val says = when (e.key) { Key.DirectionLeft -> Says.Left; Key.DirectionRight -> Says.Right; Key.DirectionUp -> Says.Tie; else -> null } ?: return@onKeyEvent false
                // Holding a button down is one answer, not several.
                if (e.type == KeyEventType.KeyDown && e.nativeKeyEvent.repeatCount == 0) give(says); true
            }.now().remembered(page, "pair").focusable().semantics { contentDescription = "Left or right picks, up says both the same" }, Arrangement.spacedBy(24.dp)) {
                if (p != null) {
                    // The next two come in from both sides, and meet with a small bounce.
                    // The sides stay, with what is in them: making new players would hold up everything that moves.
                    val come = remember(p.two) { Animatable(0f) }; LaunchedEffect(p.two) { come.animateTo(1f, spring(.62f, 420f)) }
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(24.dp)) {
                        for ((x, says) in listOf(p.left to Says.Left, p.right to Says.Right)) Side(a, api, m, x, says, held, menus.open == null, at, { come.value }, Modifier.onGloballyPositioned { at.put(says.word, it) })
                    }
                }
            }
            Strip(api, m, at)
            Row(Modifier.fillMaxWidth().focusProperties { up = pair; onEnter = { if (requestedFocusDirection == FocusDirection.Down) runCatching { below.requestFocus() } } }.focusGroup(), Arrangement.spacedBy(12.dp, Alignment.CenterHorizontally)) {
                Press("Not now", { give(Says.Later) }, Modifier.focusRequester(below).remembered(page, "later"))
                // Always there, as it would take the focus along when it goes.
                Press("Undo", m::undo, Modifier.alpha(if (m.undoable) 1f else .5f).remembered(page, "undo"))
                if (round != null) Press("Stop", m::finish, Modifier.remembered(page, "stop")) else {
                    Press(run.mode.label, { menus.open = Menu("How the two are chosen", Mode.entries.map { x -> Option(x.label, x == run.mode) { begin(x, m.world, m, menus) { r -> v.play(r); menus.then = "pair" } } }) }, Modifier.remembered(page, "mode"))
                    if (m.ladder?.rungs?.isNotEmpty() == true) Press("Ladder", v::ladder, Modifier.remembered(page, "steps"))
                }
                if (m.problem != null) Press("Try again", m::again)
            }
        }
        if (p != null) for (f in fly) key(f) { Flying(api, m, f, { at["rung-${f.id}"] }) { to -> to?.let { juice.ring(it.center, 34f, if (f.won) Ink.accent else Ink.dim) }; fly = fly - f } }
        juice.Over(); m.cheer?.takeIf { it !== seen }?.let { Shout(it.shout, it) }
    }
}

/** The question, or how the run goes, and beside it how many in a row. */
@Composable private fun Head(m: Matching) = Row(Modifier.fillMaxWidth().heightIn(min = 50.dp), Arrangement.spacedBy(18.dp), Alignment.CenterVertically) {
    val r = m.run; fun named(id: Long) = m.world?.by?.get(id)?.name ?: ""
    val (title, goes) = when (r) {
        is Run.Climb -> "${named(r.id)} climbs" to "Between #${r.lo + 1} and #${r.hi + 1} of ${r.order.size + 1}"
        is Run.Crown -> "${named(r.id)} has the crown" to (if (r.streak > 0) "${r.streak} held  ·  " else "") + "${r.left.size} to go"
        is Run.Cup -> r.name to if (r.round.size > 2) "Match ${r.through.size + 1} of ${r.round.size / 2}" else "Who wins gets a trophy"
        is Run.Open -> when (m.kind) { "performer" -> "Who would you rather see more of?"; "studio" -> "Which studio would you rather see more of?"; else -> "Which would you rather see more of?" } to (m.pair?.scene?.let { "Both are in ${it.title}" } ?: "Every pick moves them on your ladder")
    }
    Column(Modifier.weight(1f)) {
        Heading(title)
        val why = m.problem?.let { (if (m.waiting > 0) (if (m.waiting == 1) "One answer isn’t" else "${m.waiting} answers aren’t") + " saved yet. " else "") + "$it." }
        if (why != null) Text(why, color = Ink.bad, fontSize = 14.sp, lineHeight = 20.sp, maxLines = 1) else m.told?.let { t -> val pop = remember(t) { Animatable(0f) }; LaunchedEffect(t) { pop.animateTo(1f, spring(.5f, 500f)) }
            Text(t.text, Modifier.graphicsLayer { alpha = pop.value.coerceIn(0f, 1f); translationY = (1 - pop.value) * 10 * density }, color = Ink.third, fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis) } ?: Dim(goes, lines = 1)
    }
    // A quick round counts its own row.
    if (m.round == null) Streak(m.streak, m.ended)
    val tie = m.chosen == Says.Tie; Text("↑  Both the same", Modifier.clip(round(12)).background(if (tie) Ink.accent else Ink.panel).padding(horizontal = 14.dp, vertical = 7.dp), color = if (tie) Ink.on else Ink.text, fontSize = 14.sp)
}

private fun slot(bar: Rect, i: Int, n: Int): Rect { val w = bar.width / n; return Rect(bar.left + i * w, bar.top, bar.left + (i + 1) * w, bar.bottom) }
/** How far the ladder is: a slot for each of the best known ones, which fills with every pick. Among new faces a bar counts everyone. In a run with an end, how far that is. */
@Composable private fun Slots(m: Matching, lit: Set<Long>, modifier: Modifier) {
    val w = m.world; val r = m.run; val asked = m.pair?.two; val steps = when (r) { is Run.Crown -> r.of to r.of - r.left.size; is Run.Cup -> r.round.size / 2 to r.through.size; else -> null }
    val part = if (w == null || m.slots.isEmpty()) 0f else if (r.mode == Mode.New) w.all.count { w.picks(it.id) >= Run.PLACED } / w.all.size.toFloat() else m.slots.sumOf { minOf(w.picks(it), Run.PLACED) } / (Run.PLACED * m.slots.size).toFloat()
    val shown = animateFloatAsState(part, tween(700), label = "part"); val flash = remember { Animatable(0f) }; LaunchedEffect(lit) { if (lit.isNotEmpty()) { flash.snapTo(0f); flash.animateTo(1f, tween(650)) } }
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        val (up, accent, third, on) = listOf(Ink.up, Ink.accent, Ink.third, Ink.text)
        Box(modifier.weight(1f).height(16.dp)) { Canvas(Modifier.fillMaxSize().graphicsLayer()) {
            val edge = CornerRadius(3.dp.toPx())
            if (steps != null) for (i in 0 until steps.first) slot(Rect(Offset.Zero, size), i, steps.first).let { s -> drawRoundRect(if (i < steps.second) accent else if (i == steps.second) third else up, s.topLeft + Offset(2.dp.toPx(), 4.dp.toPx()), Size(s.width - 4.dp.toPx(), 6.dp.toPx()), edge) }
            else if (r is Run.Climb) { val n = r.order.size + 1f; drawRoundRect(up, Offset(0f, 4.dp.toPx()), Size(size.width, 6.dp.toPx()), edge); drawRoundRect(accent, Offset(size.width * r.lo / n, 4.dp.toPx()), Size(size.width * (r.hi - r.lo + 1) / n, 6.dp.toPx()), edge) }
            else if (r.mode == Mode.New) { drawRoundRect(up, Offset(0f, 4.dp.toPx()), Size(size.width, 6.dp.toPx()), edge); drawRoundRect(accent, Offset(0f, 4.dp.toPx()), Size(size.width * shown.value, 6.dp.toPx()), edge) }
            else m.slots.forEachIndexed { i, id ->
                val s = slot(Rect(Offset.Zero, size), i, m.slots.size); val gap = minOf(2.dp.toPx(), s.width / 4); val full = minOf(w?.picks(id) ?: 0, Run.PLACED) / Run.PLACED.toFloat(); val now = asked != null && (id == asked.left || id == asked.right)
                drawRoundRect(up, s.topLeft, Size(s.width - gap, size.height), edge)
                if (full > 0) drawRoundRect(if (id in lit) third else accent, s.topLeft + Offset(0f, size.height * (1 - full)), Size(s.width - gap, size.height * full), edge)
                if (now) drawRoundRect(on, s.topLeft, Size(s.width - gap, size.height), edge, Stroke(1.5.dp.toPx()))
            }
        }
        // Over them and by itself, so that the hundred below aren't drawn again and again: up to nearly twice its size, and back.
        if (lit.isNotEmpty() && steps == null && r !is Run.Climb && r.mode != Mode.New) Canvas(Modifier.fillMaxSize()) {
            val edge = CornerRadius(3.dp.toPx()); m.slots.forEachIndexed { i, id -> if (id in lit) {
                val s = slot(Rect(Offset.Zero, size), i, m.slots.size); val gap = minOf(2.dp.toPx(), s.width / 4)
                 val f = sin(flash.value * PI).toFloat(); val b = Offset((3.dp.toPx() + s.width * .35f).coerceAtMost(6.dp.toPx()), 6.dp.toPx()) * f; drawRoundRect(third, s.topLeft - b * 2f, Size(s.width - gap + b.x * 4, size.height + b.y * 4), edge, alpha = .25f * f); drawRoundRect(third, s.topLeft - b, Size(s.width - gap + b.x * 2, size.height + b.y * 2), edge, alpha = f)
            } }
        } }
        if (steps == null && r !is Run.Climb && w != null) { Percent(shown, if (lit.isEmpty()) Ink.text else Ink.third); Dim(if (r.mode == Mode.New) "of all placed" else "of top ${m.slots.size} placed") }
    }
}

/** By itself, as it is written anew while it counts. */
@Composable private fun Percent(part: State<Float>, colour: Color) = Text("%.1f%%".format(part.value * 100), color = colour, style = Tight, fontSize = 23.sp, lineHeight = 26.sp)
/** The minute of a quick round, with its points. */
@Composable private fun Clock(m: Matching, r: Minute) {
    var left by remember { mutableLongStateOf(Minute.LONG) }
    LaunchedEffect(r.ends) { while (true) { left = (r.ends - System.nanoTime() / 1_000_000).coerceAtLeast(0); delay(100) } }
    Row(Modifier.fillMaxWidth().height(24.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Text("%,d".format(r.score), style = Tight, fontSize = 24.sp, lineHeight = 24.sp)
        val pop = remember(r.answers) { Animatable(1.7f) }; LaunchedEffect(r.answers) { pop.animateTo(1f, spring(.45f, 500f)) }
        if (r.gained > 0) Text("+${r.gained}", Modifier.graphicsLayer { scaleX = pop.value; scaleY = pop.value }, color = Ink.third, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
        if (r.combo > 1) Text("×${r.combo} ${r.name}", color = Ink.accent, fontSize = 15.sp, fontWeight = FontWeight.Bold)
        val hurry = left < 10_000; val colour = if (hurry) Ink.bad else Ink.accent; val back = Ink.up
        Canvas(Modifier.weight(1f).height(8.dp)) { val e = CornerRadius(size.height / 2); drawRoundRect(back, cornerRadius = e); drawRoundRect(colour, size = Size(size.width * left / Minute.LONG, size.height), cornerRadius = e) }
        Text("0:%02d".format(minOf(59, (left + 999) / 1000)), Modifier.width(48.dp), color = if (hurry) Ink.bad else Ink.text, style = Tight, fontSize = 22.sp, lineHeight = 24.sp)
    }
}

@Composable private fun RowScope.Side(a: Alcova, api: Api, m: Matching, x: PairSide, says: Says, held: Boolean, live: Boolean, at: Spots, /** From 0 to 1, and a little over it: how far it is in */ come: () -> Float, modifier: Modifier) {
    val l = m.ladder; val rung = l?.rungs?.firstOrNull { it.id == x.id }; val c = m.chosen; val won = c == says; val lost = c != null && !won && c != Says.Tie; val lights = won || c == Says.Tie
    // The next ones begin as they are, and don't come back from how the last ones went.
    val two = m.pair?.two; val scale = remember(two) { Animatable(1f) }; val away = remember(two) { Animatable(0f) }; val out = if (says == Says.Left) -1 else 1
    // Who wasn't picked tips over and away. Both the same lean to each other.
    LaunchedEffect(two, c) { if (c != null) { launch { away.animateTo(if (lost) 1f else if (c == Says.Tie) -.3f else 0f, tween(240)) }; scale.animateTo(if (won) 1.05f else if (lost) .84f else 1f, if (won) spring(.38f, 700f) else tween(220)) } }
    Column(modifier.weight(1f).graphicsLayer {
        // Nothing here is see-through: that would need a second large picture for every frame.
        val x = come(); val gone = away.value.coerceAtLeast(0f); scaleX = scale.value; scaleY = scale.value
        translationX = out * ((1 - x) * 150 + away.value * 44).dp.toPx(); translationY = (gone * 20).dp.toPx(); rotationZ = out * gone * 5
    }.clip(Round).drawWithContent { drawContent(); val gone = away.value; if (gone > 0) drawRect(Ink.bg, alpha = gone * .86f) }.background(Ink.panel).border(if (lights) 4.dp else 1.dp, if (lights) Ink.accent else Ink.line, Round)) {
        // All at once when there are enough to fill it, else one after another.
        // They stand still while something else moves, and the next ones begin one after another.
        val on = live && a.asking == null && c == null; val begin = if (says == Says.Left) 600L else 680L
        Box(Modifier.fillMaxWidth().weight(1f).background(Ink.up)) {
            if (x.scenes.size < 3) Clips(api, x.scenes, on, Modifier.fillMaxSize(), begin)
            else Column(verticalArrangement = Arrangement.spacedBy(3.dp)) { remember(x.scenes) { x.scenes.take(4).chunked(2).map { r -> r.map(::listOf) } }.forEachIndexed { i, row -> Row(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) { row.forEachIndexed { k, one -> Clips(api, one, on, Modifier.weight(1f).fillMaxHeight(), begin + 160 * (i * 2 + k)) } } } }
            if (lights) Mark(m, c == Says.Tie)
        }
        Row(Modifier.fillMaxWidth().height(68.dp).padding(horizontal = 12.dp, vertical = 6.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            val arrow = @Composable { Text(if (says == Says.Left) "←" else "→", Modifier.clip(round(12)).background(if (held) Ink.accent else Ink.up).padding(horizontal = 14.dp, vertical = 6.dp), color = if (held) Ink.on else Ink.dim, fontSize = 20.sp, fontWeight = FontWeight.Bold) }
            if (says == Says.Left) arrow()
            x.picture?.let { AsyncImage(api.picture(it, 480), null, Modifier.size(if (m.kind == "performer") 42.dp else 72.dp, 56.dp).onGloballyPositioned { p -> at.put("face-${x.id}", p) }.clip(round(10)), contentScale = if (m.kind == "performer") ContentScale.Crop else ContentScale.Fit) }
            Column(Modifier.weight(1f)) { Text((if ((m.run as? Run.Crown)?.id == x.id) "♛ " else "") + x.name, style = Name, fontSize = 20.sp, lineHeight = 25.sp, maxLines = 1, overflow = TextOverflow.Ellipsis); Dim(rung?.let { "#${l.place(x.id)}  ·  ${it.record}" } ?: "No picks yet", lines = 1) }
            if (says == Says.Right) arrow()
        }
    }
}

/** What a pick looks like for a moment: a heart, a crown, or that both are the same. In a quick round its points come with it. */
@Composable private fun BoxScope.Mark(m: Matching, tie: Boolean) {
    val t = remember { Animatable(.2f) }; LaunchedEffect(Unit) { t.animateTo(1f, spring(.4f, 600f)) }
    Column(Modifier.align(Alignment.Center).graphicsLayer { scaleX = t.value; scaleY = t.value; rotationZ = (1 - t.value) * -20 }, horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(92.dp).background(Ink.accent, CircleShape), Alignment.Center) {
            if (tie) Text("=", color = Ink.on, style = Tight, fontSize = 60.sp, lineHeight = 60.sp) else Drawn(if (m.run is Run.Crown) listOf(Stroked(PATHS.getValue(Mode.Crown), filled = true)) else HEART, Modifier.size(54.dp), Ink.on)
        }
        m.round?.takeIf { it.gained > 0 }?.let { Text("+${it.gained}", Modifier.padding(top = 6.dp).background(Color(0xb3000000), CircleShape).padding(horizontal = 14.dp, vertical = 2.dp), color = Color.White, style = Tight, fontSize = 26.sp, lineHeight = 30.sp) }
    }
}
internal val HEART = listOf(Stroked("M12 20s-7.5-4.6-7.5-10.2A4.3 4.3 0 0 1 12 7.2a4.3 4.3 0 0 1 7.5 2.6C19.5 15.4 12 20 12 20z", filled = true))

/** What came out of it. */
@Composable private fun Ended(a: Alcova, api: Api, page: Page, v: Versus, m: Matching) {
    val r = m.run; val q = m.round; val menus = LocalMenus.current; fun named(id: Long) = m.world?.by?.get(id)?.name ?: ""
    val (id, title, text) = when {
        r is Run.Climb -> Triple(r.id, if (r.n > 0) "#${m.ladder?.place(r.id) ?: (r.lo + 1)} on your ladder" else "Nobody to meet", if (r.n > 0) "After ${picks(r.n)}" else "There is nobody else to pick between.")
        r is Run.Crown -> Triple(r.id, if (r.kings.size < 2) "Still has the crown" else "Has the crown now", if (r.kings.size < 2) "After ${picks(r.n)}" else "It went from ${r.kings.joinToString(" to ", transform = ::named)}.")
        r is Run.Cup -> Triple(r.round.firstOrNull() ?: 0L, when (r.final) { Says.Later -> "Ahead without a final"; Says.Tie -> "Shared first place"; else -> "Won the tournament" }, when (r.final) { Says.Later -> "Out of ${r.order.size}. There is no trophy without a final."; Says.Tie -> "Out of ${r.order.size}, with ${named(r.lost)}. Both get a trophy."; else -> "Out of ${r.order.size}, with ${named(r.lost)} in second place" })
        q != null -> Triple(0L, if (q.record) "New best score!" else "Time!", picks(q.answers) + (if (q.best > 1) ", with a combo of ${q.best}" else "") + ". " + if (!q.record) "Your best is %,d.".format(q.high) else if (q.high > 0) "Your best was %,d.".format(q.high) else "That is the one to beat.")
        else -> Triple(0L, "That was all", "You picked between all of these. Let others come up, or undo the last pick.")
    }
    Column(Modifier.fillMaxSize().padding(Edge), Arrangement.spacedBy(12.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        // It comes up with a bounce, and the points count up.
        val come = remember { Animatable(.3f) }; LaunchedEffect(Unit) { come.animateTo(1f, spring(.45f, 300f)) }; val count = remember { Animatable(0f) }; LaunchedEffect(Unit) { count.animateTo(1f, tween(1100, easing = FastOutSlowInEasing)) }
        Box(Modifier.size(64.dp).graphicsLayer { scaleX = come.value; scaleY = come.value; rotationZ = (1 - come.value) * -40 }.background(Ink.third, CircleShape), Alignment.Center) { Drawn(listOf(Stroked(PATHS.getValue(r.mode))), Modifier.size(40.dp), Ink.bg) }
        if (q != null) Text("%,d".format((q.score * count.value).roundToInt()), color = Ink.accent, style = Tight, fontSize = 64.sp, lineHeight = 66.sp)
        m.world?.by?.get(id)?.let { o -> o.picture?.let { AsyncImage(api.picture(it, 480), null, Modifier.size(if (m.kind == "performer") 112.dp else 220.dp, if (m.kind == "performer") 158.dp else 120.dp).clip(Round), contentScale = if (m.kind == "performer") ContentScale.Crop else ContentScale.Fit) }; Title(o.name) }
        Heading(title); Dim(text)
        m.ladder?.rungs?.firstOrNull { it.id == id }?.cups?.takeIf { r is Run.Cup && it > 1 }?.let { Text("$it trophies now", color = Ink.third, fontSize = 15.sp, fontWeight = FontWeight.SemiBold) }
        Row(Modifier.padding(top = 8.dp), Arrangement.spacedBy(12.dp)) {
            // The last answer may still be on its way through the remote: left and right only move the focus here.
            if (r is Run.Open && q == null) { Press("Who comes up", { who(a, m, menus) }, Modifier.now().remembered(page, "whom")); Press("Ladder", v::ladder, Modifier.remembered(page, "steps")); Press("Undo", m::undo, Modifier.alpha(if (m.undoable) 1f else .5f)) }
            else { Press(if (r is Run.Climb) "Go on mixed" else "Another one", m::another, Modifier.now(), strong = true); if (r !is Run.Climb) Press("Go on mixed", { m.start(Run.Open()) }); Press("Ladder", v::ladder) }
        }
    }
}
