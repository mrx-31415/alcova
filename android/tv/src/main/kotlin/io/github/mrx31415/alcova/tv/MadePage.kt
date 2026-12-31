package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Block
import io.github.mrx31415.alcova.core.MyPage
import io.github.mrx31415.alcova.core.Named
import io.github.mrx31415.alcova.core.asScene
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Bar
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Line
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.Tight
import io.github.mrx31415.alcova.shared.rememberMade
import kotlin.math.min
import kotlinx.coroutines.flow.first

/** A page a plugin made: it gave data, and everything seen here is drawn by Alcova. Up and down go through it, also past what can't be pressed. */
@Composable fun MadePage(a: Alcova, api: Api, page: Page.Made) = MadePart(a, api, page, page.of, true)
/** The same with or without its name above, as part of a plugin's own page. */
@Composable fun MadePart(a: Alcova, api: Api, page: Page, of: MyPage, alone: Boolean) {
    val m = rememberMade(api, of); val p = m.shown; val cards = m.cards
    LazyColumn(Modifier.fillMaxSize().testTag("made"), contentPadding = PaddingValues(top = if (alone) Edge else 8.dp, bottom = Edge), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (alone) item("head") { Reads(page, "head", first = true) { Title(p?.page?.name ?: of.name); p?.let { Dim("Made by ${it.by}. Only you see this.") }; p?.page?.about?.let { Dim(it) } } }
        else p?.page?.about?.let { item("head") { Reads(page, "${of.id}-head") { Dim(it) } } }
        m.problem?.let { item("problem") { Row(Modifier.padding(horizontal = Edge), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) { Text("$it.", color = Ink.bad); Press("Try again", m::again, Modifier.remembered(page, "again")) } } }
        p?.page?.sections?.forEachIndexed { n, s ->
            if (s.title != null || s.about != null) item("s$n") { Column(Modifier.padding(start = Edge, end = Edge, top = 22.dp, bottom = 4.dp)) { s.title?.let { Heading(it) }; s.about?.let { Dim(it) } } }
            s.known.forEachIndexed { k, b -> val at = "${of.id}-$n-$k"; when (b) {
                is Block.Text -> item(at) { Reads(page, at) { Text(b.text, fontSize = 16.sp, lineHeight = 23.sp) } }
                is Block.Numbers -> item(at) { Reads(page, at) { Row(horizontalArrangement = Arrangement.spacedBy(40.dp)) { for (x in b.numbers) Column { Dim(x.label); Text(x.unit.say(x.value), style = Tight, fontSize = 30.sp) } } } }
                is Block.Bars -> {
                    if (b.series.size > 1) item(at) { Row(Modifier.padding(horizontal = Edge), Arrangement.spacedBy(18.dp)) { b.series.forEachIndexed { i, x -> Text("■ $x", color = if (i == 0) Ink.accent else Ink.dim, fontSize = 14.sp) } } }
                    itemsIndexed(b.rows, { i, _ -> "$at-$i" }) { i, r -> About(a, page, "$at-$i", r, r.note) {
                        Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) { r.values.forEachIndexed { j, v -> Row(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) { Bar(v / b.most, Modifier.weight(1f), if (j == 0) Ink.accent else Ink.dim); Value(b.unit.say(v)) } } }
                    } }
                }
                is Block.Lines -> {
                    if (b.points.isNotEmpty()) item(at) { Dim(listOf(b.points.first(), b.points.last()).distinct().joinToString(" to "), Modifier.padding(horizontal = Edge)) }
                    itemsIndexed(b.rows, { i, _ -> "$at-$i" }) { i, r -> About(a, page, "$at-$i", r, r.note) { Line(r.values, b.most, Modifier.weight(1f)); Value(r.value?.let(b.unit::say) ?: "") } }
                }
                is Block.Changes -> itemsIndexed(b.rows, { i, _ -> "$at-$i" }) { i, r -> About(a, page, "$at-$i", r, null) {
                    Text(if (r.to > r.from) "↗" else if (r.to < r.from) "↘" else "→", color = if (r.to > r.from) Ink.accent else Ink.dim, fontSize = 18.sp); Text("${b.unit.say(r.from)} → ${b.unit.say(r.to)}", fontSize = 15.sp)
                } }
                is Block.Things -> item(at) { Column { b.title?.let { Dim(it, Modifier.padding(horizontal = Edge)) }
                    LazyRow(contentPadding = PaddingValues(horizontal = Edge, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) { itemsIndexed(b.things) { i, t -> Press(t.thing.name + (t.note?.let { "  ·  $it" } ?: ""), { a.open(t.thing) }, Modifier.remembered(page, "$at-$i")) } } } }
                is Block.Scenes -> item(at) { LazyRow(contentPadding = PaddingValues(horizontal = Edge, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(20.dp)) {
                    val there = b.scenes.mapNotNull { x -> cards[x.id]?.let { it to x.note } }
                    itemsIndexed(there) { _, (c, note) -> SceneCard(api, c, Modifier.width(248.dp).remembered(page, "$at-${c.id}"), { a.go(Page.Scene(it.asScene())) }, note) }
                } }
                Block.Unknown -> {}
            } }
        }
    }
}
@Composable private fun Value(text: String) = Text(text, Modifier.width(72.dp), fontSize = 14.sp, textAlign = TextAlign.End, maxLines = 1)

/** Something to read. It takes the focus without a press doing anything, as a remote can't scroll otherwise. */
@Composable private fun Reads(page: Page, key: String, first: Boolean = false, content: @Composable () -> Unit) {
    var on by remember { mutableStateOf(false) }
    Column(Modifier.padding(horizontal = Edge - 12.dp).fillMaxWidth().remembered(page, key, first).onFocusChanged { on = it.isFocused }.focusable().clip(Round).background(if (on) Ink.panel else Color.Transparent).padding(horizontal = 12.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp)) { content() }
}
/** A row about something. OK shows its scenes, if it is something in the library. */
@Composable private fun About(a: Alcova, page: Page, key: String, r: Named, note: String?, content: @Composable RowScope.() -> Unit) = Wide({ r.thing?.let(a::open) }, Modifier.remembered(page, key)) {
    Row(Modifier.fillMaxWidth().heightIn(min = 40.dp).padding(horizontal = 12.dp, vertical = 4.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        Column(Modifier.width(230.dp)) { Text(r.name, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis); note?.let { Dim(it, lines = 1) } }
        content()
    }
}
