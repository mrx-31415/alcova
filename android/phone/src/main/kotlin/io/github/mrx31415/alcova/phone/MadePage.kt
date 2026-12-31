package io.github.mrx31415.alcova.phone

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Block
import io.github.mrx31415.alcova.core.Card
import io.github.mrx31415.alcova.core.Named
import io.github.mrx31415.alcova.core.asScene
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Bar
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Line
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.rememberMade
import kotlin.math.min
import kotlinx.coroutines.flow.first

/** A page a plugin made: it gave data, and everything seen here is drawn by Alcova. */
@Composable fun MadePage(a: Alcova, api: Api, page: Page.Made) {
    val m = rememberMade(api, page.of); val p = m.shown; val cards = m.cards
    Over(p?.page?.name ?: page.of.name, { a.back() }, p?.let { "Made by ${it.by}. Only you see this" }) { LazyColumn(Modifier.testTag("made"), contentPadding = PaddingValues(bottom = 40.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        m.problem?.let { item("problem") { Trouble(it, m::again) } }
        p?.page?.about?.let { item("about") { Dim(it, Modifier.padding(horizontal = Side)) } }
        p?.page?.sections?.forEachIndexed { n, s ->
            if (s.title != null || s.about != null) item("s$n") { Column(Modifier.padding(start = Side, end = Side, top = 14.dp)) { s.title?.let { Heading(it) }; s.about?.let { Dim(it) } } }
            s.known.forEachIndexed { k, b -> item("b$n-$k") { Shown(a, api, b, cards) } }
        }
    } }
}

@Composable private fun Shown(a: Alcova, api: Api, b: Block, cards: Map<Long, Card>) { when (b) {
    is Block.Text -> Text(b.text, Modifier.padding(horizontal = Side), lineHeight = 22.sp)
    is Block.Numbers -> FlowRow(Modifier.padding(horizontal = Side), Arrangement.spacedBy(28.dp), Arrangement.spacedBy(10.dp)) { for (x in b.numbers) Column { Dim(x.label); Text(x.unit.say(x.value), fontSize = 24.sp, fontWeight = FontWeight.SemiBold) } }
    is Block.Bars -> Column {
        if (b.series.size > 1) Row(Modifier.padding(horizontal = Side), Arrangement.spacedBy(16.dp)) { b.series.forEachIndexed { i, x -> Text("■ $x", color = if (i == 0) Ink.accent else Ink.dim, fontSize = 13.sp) } }
        for (r in b.rows) About(a, r, r.note) { r.values.forEachIndexed { j, v -> Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) { Bar(v / b.most, Modifier.weight(1f), if (j == 0) Ink.accent else Ink.dim); Value(b.unit.say(v)) } } }
    }
    is Block.Lines -> Column {
        if (b.points.isNotEmpty()) Dim(listOf(b.points.first(), b.points.last()).distinct().joinToString(" to "), Modifier.padding(horizontal = Side))
        for (r in b.rows) About(a, r, r.note) { Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) { Line(r.values, b.most, Modifier.weight(1f)); Value(r.value?.let(b.unit::say) ?: "") } }
    }
    is Block.Changes -> Column { for (r in b.rows) About(a, r, null) { Text((if (r.to > r.from) "↗ " else if (r.to < r.from) "↘ " else "→ ") + "${b.unit.say(r.from)} → ${b.unit.say(r.to)}", color = if (r.to > r.from) Ink.accent else Ink.dim, fontSize = 14.sp) } }
    is Block.Things -> Column(Modifier.padding(horizontal = Side)) { b.title?.let { Dim(it) }; FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { for (t in b.things) AssistChip({ a.open(t.thing) }, { Text(t.thing.name + (t.note?.let { "  ·  $it" } ?: "")) }) } }
    is Block.Scenes -> LazyRow(contentPadding = PaddingValues(horizontal = Side), horizontalArrangement = Arrangement.spacedBy(12.dp)) { items(b.scenes.filter { it.id in cards }) { x -> SceneCard(api, cards[x.id], Modifier.width(220.dp), x.note) { a.go(Page.Scene(it.asScene())) } } }
    Block.Unknown -> {}
} }
@Composable private fun Value(text: String) = Text(text, Modifier.width(64.dp), fontSize = 13.sp, textAlign = TextAlign.End, maxLines = 1)
/** A row about something, its name above. A tap shows its scenes, if it is something in the library. */
@Composable private fun About(a: Alcova, r: Named, note: String?, content: @Composable ColumnScope.() -> Unit) = Column(Modifier.fillMaxWidth().clickable(r.thing != null) { r.thing?.let(a::open) }.heightIn(min = 48.dp).padding(horizontal = Side, vertical = 6.dp), Arrangement.spacedBy(4.dp)) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Bottom) { Text(r.name, Modifier.weight(1f, false), fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis); note?.let { Dim(it, lines = 1) } }; content()
}
