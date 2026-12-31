package io.github.mrx31415.alcova.tv

import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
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
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.boundsInRoot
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
import androidx.tv.material3.ClickableSurfaceDefaults
import androidx.tv.material3.Surface
import androidx.tv.material3.Text
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Among
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Mode
import io.github.mrx31415.alcova.core.PairSide
import io.github.mrx31415.alcova.core.Round as Minute
import io.github.mrx31415.alcova.core.Run
import io.github.mrx31415.alcova.core.Says
import io.github.mrx31415.alcova.core.Thing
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
import io.github.mrx31415.alcova.shared.round
import kotlinx.coroutines.delay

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
@Composable private fun Modifier.now(): Modifier { val me = remember { FocusRequester() }; LaunchedEffect(Unit) { runCatching { me.requestFocus() } }; return focusRequester(me) }

// How to choose ------------------------------------------------------------------------------------

private val PATHS = mapOf(
    Mode.Mixed to "M3.5 7H7l9.5 10h4M3.5 17H7l2.8-3M13.7 9.9 16.5 7h4M17.8 4.2 20.6 7l-2.8 2.8M17.8 14.2l2.8 2.8-2.8 2.8", Mode.New to "M11 4.5l1.9 5.1 5.1 1.9-5.1 1.9L11 18.5l-1.9-5.1L4 11.5l5.1-1.9zM18.5 3.5v4M16.5 5.5h4M19 16.5v4M17 18.5h4",
    Mode.Quick to "M13 3 5.5 13.5H11L10 21l8-11h-5.5z", Mode.Climb to "M3.5 20h4.5v-4.5h4.5V11H17V6.5h3.5M4 11.5l6.5-6.5M6.5 4.5h4.2v4.2", Mode.Crown to "M4 17.5 3 7.5l5 4 4-6.5 4 6.5 5-4-1 10zM4.5 20.5h15",
    Mode.Cup to "M7.5 4h9v5.5a4.5 4.5 0 0 1-9 0zM7.5 5.5H4v1.8a3.5 3.5 0 0 0 3.5 3.5M16.5 5.5H20v1.8a3.5 3.5 0 0 1-3.5 3.5M12 14v3.5M8.5 20.5h7M9.5 20.5l.5-3h4l.5 3")
/** The web app's drawing for this mode. */
@Composable private fun Drawn(mode: Mode, colour: Color, modifier: Modifier) { val path = remember(mode) { PathParser().parsePathString(PATHS.getValue(mode)).toPath() }
    Canvas(modifier) { scale(size.minDimension / 24, Offset.Zero) { drawPath(path, colour, style = Stroke(1.8f, cap = StrokeCap.Round, join = StrokeJoin.Round)) } } }

@Composable private fun Ways(a: Alcova, page: Page, v: Versus, m: Matching) = Column(Modifier.fillMaxSize().padding(horizontal = Edge, vertical = 30.dp).testTag("ways"), Arrangement.spacedBy(16.dp)) {
    val menus = LocalMenus.current; val w = m.world; val l = m.ladder; val many = plural(m.kind)
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(24.dp), Alignment.CenterVertically) {
        Title(v.name)
        Box(Modifier.weight(1f)) { if (v.kinds.size > 1) Pills(v.kinds.map { it.second }, v.kinds.indexOfFirst { it.first == m.kind }.coerceAtLeast(0), { v.turn(v.kinds[it].first) }, page, "kind") }
        Dim(listOfNotNull(picks(m.picked), l?.takeIf { it.of > 0 }?.let { "%,d of %,d on the ladder".format(it.rungs.size, it.of) }).joinToString("  ·  "))
    }
    m.problem?.let { Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) { Text("$it.", color = Ink.bad); Press("Try again", m::again, Modifier.remembered(page, "again")) } }
    val go = { mode: Mode -> begin(mode, w, m, menus) { v.play(it) } }
    for (row in Mode.entries.chunked(3)) Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp)) { for (mode in row) Surface({ go(mode) }, Modifier.weight(1f).height(156.dp).remembered(page, "way-${mode.name}", mode == Mode.Mixed), shape = ClickableSurfaceDefaults.shape(Round), scale = ClickableSurfaceDefaults.scale(focusedScale = 1.03f),
        colors = ClickableSurfaceDefaults.colors(containerColor = Ink.panel, contentColor = Ink.text, focusedContainerColor = Ink.accent, focusedContentColor = Ink.on)) {
        Column(Modifier.fillMaxSize().padding(16.dp), Arrangement.spacedBy(6.dp)) {
            Drawn(mode, androidx.tv.material3.LocalContentColor.current, Modifier.size(34.dp))
            Text(mode.label, style = Tight, fontSize = 22.sp, lineHeight = 26.sp); Text(if (mode == Mode.Quick && m.high > 0) "Your best is %,d points".format(m.high) else mode.about, fontSize = 14.sp, lineHeight = 18.sp, maxLines = 2)
        }
    } }
    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
        Press("Who comes up: ${m.among.say()}", { who(a, m, menus) }, Modifier.remembered(page, "who"), strong = m.among != Among())
        if (l != null && l.rungs.isNotEmpty()) Press("Ladder", v::ladder, Modifier.remembered(page, "ladder"))
        w?.let { Dim("%,d $many can come up".format(it.all.size)) }
    }
}
private fun plural(kind: String) = when (kind) { "performer" -> "performers"; "studio" -> "studios"; else -> "tags" }
private fun picks(n: Int) = if (n == 1) "1 pick" else "%,d picks".format(n)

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
    val at = remember { HashMap<Any, Rect>() }; val pair = remember { FocusRequester() }; val below = remember { FocusRequester() }
    var held by remember { mutableStateOf(false) }; var lit by remember { mutableStateOf(emptySet<Long>()) }
    val whole = { at[Unit] ?: Rect.Zero }; val seen = remember { m.cheer }
    LaunchedEffect(m.cheer) { val c = m.cheer; if (c != null && c !== seen && c.confetti) juice.confetti(whole().let { Offset(it.center.x, it.height * .4f) }) }
    // The clock stops for whatever is over the page.
    LaunchedEffect(menus.open == null, a.asking == null) { if (a.asking != null) m.stop() }
    /** Sparks from who was asked about to their slots, which then light up, and burst when that gives them a place. */
    fun give(says: Says) {
        val two = m.pair?.two ?: return; val w = m.world; if (!m.give(says) || says == Says.Later) return
        val ids = listOf(two.left to "left", two.right to "right"); val bar = at["bar"] ?: return
        for ((id, side) in ids) { val i = m.slots.indexOf(id); val from = at[side]?.center ?: continue; if (m.round == null && m.run.mode != Mode.New && i >= 0) juice.sparks(from, slot(bar, i, m.slots.size).center) }
        lit = ids.mapTo(HashSet()) { it.first }
        if (w != null) for ((id, _) in ids) if (w.picks(id) == Run.PLACED - 1) m.slots.indexOf(id).takeIf { it >= 0 }?.let { juice.burst(slot(bar, it, m.slots.size).center) }
    }
    LaunchedEffect(lit) { if (lit.isNotEmpty()) { delay(1100); lit = emptySet() } }
    Box(Modifier.fillMaxSize().onGloballyPositioned { at[Unit] = it.boundsInRoot() }.testTag("compare")) {
        if (p == null && !m.loading && m.problem == null) Ended(a, api, page, v, m)
        else Column(Modifier.fillMaxSize().padding(horizontal = Edge, vertical = 22.dp), Arrangement.spacedBy(12.dp)) {
            Head(m)
            if (round != null) Clock(m, round) else Slots(m, lit, Modifier.onGloballyPositioned { at["bar"] = it.boundsInRoot() })
            Row(Modifier.fillMaxWidth().weight(1f).focusRequester(pair).onFocusChanged { held = it.isFocused }.focusProperties { down = below }.onKeyEvent { e ->
                val says = when (e.key) { Key.DirectionLeft -> Says.Left; Key.DirectionRight -> Says.Right; Key.DirectionUp -> Says.Tie; else -> null } ?: return@onKeyEvent false
                // Holding a button down is one answer, not several.
                if (e.type == KeyEventType.KeyDown && e.nativeKeyEvent.repeatCount == 0) give(says); true
            }.now().remembered(page, "pair").focusable().semantics { contentDescription = "Left or right picks, up says both the same" }, Arrangement.spacedBy(24.dp)) {
                if (p != null) key(p.two) {
                    // The next two come in from below, all at once.
                    val come = remember { Animatable(0f) }; LaunchedEffect(Unit) { come.animateTo(1f, tween(260, easing = FastOutSlowInEasing)) }
                    Row(Modifier.fillMaxWidth().graphicsLayer { alpha = come.value; translationY = (1 - come.value) * 26 * density }, Arrangement.spacedBy(24.dp)) {
                        for ((x, says) in listOf(p.left to Says.Left, p.right to Says.Right)) Side(a, api, m, x, says, held, menus.open == null, Modifier.onGloballyPositioned { at[says.word] = it.boundsInRoot() })
                    }
                }
            }
            Row(Modifier.fillMaxWidth().focusProperties { up = pair; onEnter = { if (requestedFocusDirection == FocusDirection.Down) runCatching { below.requestFocus() } } }.focusGroup(), Arrangement.spacedBy(12.dp, Alignment.CenterHorizontally)) {
                Press("Not now", { give(Says.Later) }, Modifier.focusRequester(below).remembered(page, "later"))
                // Always there, as it would take the focus along when it goes.
                Press("Undo", m::undo, Modifier.alpha(if (m.undoable) 1f else .5f).remembered(page, "undo"))
                if (round != null) Press("Stop", m::finish, Modifier.remembered(page, "stop")) else {
                    Press(run.mode.label, { menus.open = Menu("How the two are chosen", Mode.entries.map { x -> Option(x.label, x == run.mode) { begin(x, m.world, m, menus) { r -> v.play(r) } } }) }, Modifier.remembered(page, "mode"))
                    if (m.ladder?.rungs?.isNotEmpty() == true) Press("Ladder", v::ladder, Modifier.remembered(page, "steps"))
                }
                if (m.problem != null) Press("Try again", m::again)
            }
        }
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
        if (why != null) Text(why, color = Ink.bad, fontSize = 14.sp, lineHeight = 20.sp, maxLines = 1) else m.told?.let { Text(it.text, color = Ink.third, fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis) } ?: Dim(goes, lines = 1)
    }
    if (m.streak > 1) { val grow = remember(m.streak) { Animatable(1.45f) }; LaunchedEffect(m.streak) { grow.animateTo(1f, tween(260)) }
        Text("×${m.streak}", Modifier.graphicsLayer { scaleX = grow.value; scaleY = grow.value }, color = if (m.streak >= 10) Ink.accent else if (m.streak >= 5) Ink.third else Ink.text, style = Tight, fontSize = 26.sp) }
    val tie = m.chosen == Says.Tie; Text("↑  Both the same", Modifier.clip(round(12)).background(if (tie) Ink.accent else Ink.panel).padding(horizontal = 14.dp, vertical = 7.dp), color = if (tie) Ink.on else Ink.text, fontSize = 14.sp)
}

private fun slot(bar: Rect, i: Int, n: Int): Rect { val w = bar.width / n; return Rect(bar.left + i * w, bar.top, bar.left + (i + 1) * w, bar.bottom) }
/** How far the ladder is: a slot for each of the best known ones, which fills with every pick. Among new faces a bar counts everyone. In a run with an end, how far that is. */
@Composable private fun Slots(m: Matching, lit: Set<Long>, modifier: Modifier) {
    val w = m.world; val r = m.run; val asked = m.pair?.two; val steps = when (r) { is Run.Crown -> r.of to r.of - r.left.size; is Run.Cup -> r.round.size / 2 to r.through.size; else -> null }
    val part = if (w == null || m.slots.isEmpty()) 0f else if (r.mode == Mode.New) w.all.count { w.picks(it.id) >= Run.PLACED } / w.all.size.toFloat() else m.slots.sumOf { minOf(w.picks(it), Run.PLACED) } / (Run.PLACED * m.slots.size).toFloat()
    val shown by animateFloatAsState(part, tween(700), label = "part")
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        val (up, accent, third, on) = listOf(Ink.up, Ink.accent, Ink.third, Ink.text)
        Canvas(modifier.weight(1f).height(14.dp)) {
            val edge = CornerRadius(3.dp.toPx())
            if (steps != null) for (i in 0 until steps.first) slot(Rect(Offset.Zero, size), i, steps.first).let { s -> drawRoundRect(if (i < steps.second) accent else if (i == steps.second) third else up, s.topLeft + Offset(2.dp.toPx(), 4.dp.toPx()), Size(s.width - 4.dp.toPx(), 6.dp.toPx()), edge) }
            else if (r is Run.Climb) { val n = r.order.size + 1f; drawRoundRect(up, Offset(0f, 4.dp.toPx()), Size(size.width, 6.dp.toPx()), edge); drawRoundRect(accent, Offset(size.width * r.lo / n, 4.dp.toPx()), Size(size.width * (r.hi - r.lo + 1) / n, 6.dp.toPx()), edge) }
            else if (r.mode == Mode.New) { drawRoundRect(up, Offset(0f, 4.dp.toPx()), Size(size.width, 6.dp.toPx()), edge); drawRoundRect(accent, Offset(0f, 4.dp.toPx()), Size(size.width * shown, 6.dp.toPx()), edge) }
            else m.slots.forEachIndexed { i, id ->
                val s = slot(Rect(Offset.Zero, size), i, m.slots.size); val gap = minOf(2.dp.toPx(), s.width / 4); val full = minOf(w?.picks(id) ?: 0, Run.PLACED) / Run.PLACED.toFloat(); val now = asked != null && (id == asked.left || id == asked.right)
                drawRoundRect(up, s.topLeft, Size(s.width - gap, size.height), edge)
                if (full > 0) drawRoundRect(if (id in lit) third else accent, s.topLeft + Offset(0f, size.height * (1 - full)), Size(s.width - gap, size.height * full), edge)
                if (now) drawRoundRect(on, s.topLeft, Size(s.width - gap, size.height), edge, Stroke(1.5.dp.toPx()))
            }
        }
        if (steps == null && r !is Run.Climb && w != null) Text("%.1f%%  ".format(shown * 100) + if (r.mode == Mode.New) "of all placed" else "of top ${m.slots.size} placed", color = Ink.dim, fontSize = 13.sp)
    }
}

/** The minute of a quick round, with its points. */
@Composable private fun Clock(m: Matching, r: Minute) {
    var left by remember { mutableLongStateOf(Minute.LONG) }
    LaunchedEffect(r.ends) { while (true) { left = (r.ends - System.nanoTime() / 1_000_000).coerceAtLeast(0); delay(100) } }
    Row(Modifier.fillMaxWidth().height(24.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Text("%,d".format(r.score), style = Tight, fontSize = 24.sp, lineHeight = 24.sp)
        if (r.gained > 0) Text("+${r.gained}", color = Ink.third, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
        if (r.combo > 1) Text("×${r.combo} ${r.name}", color = Ink.accent, fontSize = 15.sp, fontWeight = FontWeight.Bold)
        val hurry = left < 10_000; val colour = if (hurry) Ink.bad else Ink.accent; val back = Ink.up
        Canvas(Modifier.weight(1f).height(8.dp)) { val e = CornerRadius(size.height / 2); drawRoundRect(back, cornerRadius = e); drawRoundRect(colour, size = Size(size.width * left / Minute.LONG, size.height), cornerRadius = e) }
        Text("0:%02d".format(minOf(59, (left + 999) / 1000)), Modifier.width(48.dp), color = if (hurry) Ink.bad else Ink.text, style = Tight, fontSize = 22.sp, lineHeight = 24.sp)
    }
}

@Composable private fun RowScope.Side(a: Alcova, api: Api, m: Matching, x: PairSide, says: Says, held: Boolean, live: Boolean, modifier: Modifier) {
    val l = m.ladder; val rung = l?.rungs?.firstOrNull { it.id == x.id }; val c = m.chosen; val won = c == says; val lost = c != null && !won && c != Says.Tie; val lights = won || c == Says.Tie
    val size by animateFloatAsState(if (won) 1.045f else if (lost) .9f else 1f, tween(200), label = "size"); val fade by animateFloatAsState(if (lost) .22f else 1f, tween(200), label = "fade")
    Column(modifier.weight(1f).graphicsLayer { scaleX = size; scaleY = size; alpha = fade }.clip(Round).background(Ink.panel).border(if (lights) 4.dp else 1.dp, if (lights) Ink.accent else Ink.line, Round)) {
        // All at once when there are enough to fill it, else one after another.
        val on = live && a.asking == null
        Box(Modifier.fillMaxWidth().weight(1f).background(Ink.up)) {
            if (x.scenes.size < 3) Clips(api, x.scenes, on, Modifier.fillMaxSize())
            else Column(verticalArrangement = Arrangement.spacedBy(3.dp)) { for (row in remember(x.scenes) { x.scenes.take(4).chunked(2).map { r -> r.map(::listOf) } }) Row(Modifier.weight(1f), Arrangement.spacedBy(3.dp)) { for (one in row) key(one[0].id) { Clips(api, one, on, Modifier.weight(1f).fillMaxHeight()) } } }
        }
        Row(Modifier.fillMaxWidth().height(68.dp).padding(horizontal = 12.dp, vertical = 6.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            val arrow = @Composable { Text(if (says == Says.Left) "←" else "→", Modifier.clip(round(12)).background(if (held) Ink.accent else Ink.up).padding(horizontal = 14.dp, vertical = 6.dp), color = if (held) Ink.on else Ink.dim, fontSize = 20.sp, fontWeight = FontWeight.Bold) }
            if (says == Says.Left) arrow()
            x.picture?.let { AsyncImage(api.picture(it, 480), null, Modifier.size(if (m.kind == "performer") 42.dp else 72.dp, 56.dp).clip(round(10)), contentScale = if (m.kind == "performer") ContentScale.Crop else ContentScale.Fit) }
            Column(Modifier.weight(1f)) { Text((if ((m.run as? Run.Crown)?.id == x.id) "♛ " else "") + x.name, style = Name, fontSize = 20.sp, lineHeight = 25.sp, maxLines = 1, overflow = TextOverflow.Ellipsis); Dim(rung?.let { "#${l.place(x.id)}  ·  ${it.record}" } ?: "No picks yet", lines = 1) }
            if (says == Says.Right) arrow()
        }
    }
}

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
        Drawn(r.mode, Ink.third, Modifier.size(52.dp))
        if (q != null) Text("%,d".format(q.score), color = Ink.accent, style = Tight, fontSize = 64.sp, lineHeight = 66.sp)
        m.world?.by?.get(id)?.let { o -> o.picture?.let { AsyncImage(api.picture(it, 480), null, Modifier.size(if (m.kind == "performer") 130.dp else 240.dp, if (m.kind == "performer") 190.dp else 130.dp).clip(Round), contentScale = if (m.kind == "performer") ContentScale.Crop else ContentScale.Fit) }; Title(o.name) }
        Heading(title); Dim(text)
        Row(Modifier.padding(top = 8.dp), Arrangement.spacedBy(12.dp)) {
            // The last answer may still be on its way through the remote: left and right only move the focus here.
            if (r is Run.Open && q == null) { Press("Who comes up", { who(a, m, menus) }, Modifier.now().remembered(page, "whom")); Press("Ladder", v::ladder, Modifier.remembered(page, "steps")); Press("Undo", m::undo, Modifier.alpha(if (m.undoable) 1f else .5f)) }
            else { Press(if (r is Run.Climb) "Go on mixed" else "Another one", m::another, Modifier.now(), strong = true); if (r !is Run.Climb) Press("Go on mixed", { m.start(Run.Open()) }); Press("Ladder", v::ladder) }
        }
    }
}

// The ladder ---------------------------------------------------------------------------------------

/** Everyone in order, best first. */
@Composable private fun Standing(a: Alcova, api: Api, page: Page, v: Versus, m: Matching) = Column(Modifier.fillMaxSize().padding(top = 32.dp).testTag("ladder"), Arrangement.spacedBy(6.dp)) {
    val menus = LocalMenus.current; val rungs = m.ladder?.rungs.orEmpty()
    Title("Ladder", rungs.size, Modifier.padding(horizontal = Edge)); Dim("${v.kinds.firstOrNull { it.first == m.kind }?.second ?: v.name}, best first by your picks", Modifier.padding(horizontal = Edge))
    LazyColumn(contentPadding = PaddingValues(top = 10.dp, bottom = Edge), verticalArrangement = Arrangement.spacedBy(4.dp)) { itemsIndexed(rungs, { _, r -> r.id }) { i, r ->
        val open = { a.open(Thing(m.kind, r.id, r.name)) }
        Wide({ menus.open = Menu("#${i + 1}  ${r.name}", listOfNotNull(Option(if (m.kind == "performer") "Open the page" else "Show the scenes") { open() }, m.world?.takeIf { it.all.size > 1 }?.let { w -> Option("Climb: find the right place") { v.play(Run.climb(w, r.id)) } })) }, if (i == 0 && page.focus?.startsWith("rung-") != true) Modifier.now().remembered(page, "rung-${r.id}") else Modifier.remembered(page, "rung-${r.id}")) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 5.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                Text("${i + 1}", Modifier.width(48.dp), color = if (i < 3) Ink.third else Ink.dim, style = Tight, fontSize = if (i < 3) 28.sp else 20.sp, maxLines = 1)
                Box(Modifier.size(if (m.kind == "performer") 40.dp else 72.dp, 52.dp).clip(round(10)).background(Ink.up)) { r.picture?.let { AsyncImage(api.picture(it, 480), null, Modifier.fillMaxSize(), contentScale = if (m.kind == "performer") ContentScale.Crop else ContentScale.Fit) } }
                Text(r.name, Modifier.weight(1f), style = Name, fontSize = 18.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (r.cups > 0) { Drawn(Mode.Cup, Ink.third, Modifier.size(20.dp)); if (r.cups > 1) Text("${r.cups}", color = Ink.third, fontSize = 14.sp) }
                Dim(r.record, lines = 1)
            }
        }
    } }
}
