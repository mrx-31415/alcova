package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Border
import androidx.tv.material3.ClickableSurfaceDefaults
import androidx.tv.material3.Surface
import androidx.tv.material3.Text
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.PairSide
import io.github.mrx31415.alcova.core.Says
import io.github.mrx31415.alcova.core.Thing
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Clips
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Matching
import io.github.mrx31415.alcova.shared.Name
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.round

/** Two beside each other. Left and right go between them and OK picks, with the other answers below. */
@Composable fun ComparePart(a: Alcova, api: Api, page: Page.Screen, m: Matching, name: String) = Column(Modifier.fillMaxSize().padding(horizontal = Edge, vertical = 28.dp).testTag("compare"), Arrangement.spacedBy(18.dp, Alignment.CenterVertically)) {
    val menus = LocalMenus.current; val p = m.pair; val l = m.ladder
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(20.dp)) {
        Column(Modifier.weight(1f)) {
            Heading(when (m.kind) { "performer" -> "Who would you rather see more of?"; "studio" -> "Which studio would you rather see more of?"; else -> "Which would you rather see more of?" })
            Dim(m.told ?: p?.scene?.let { "Both are in ${it.title}" } ?: name, lines = 1)
        }
        Dim(listOfNotNull("%,d ".format(m.picked) + if (m.picked == 1) "pick" else "picks", l?.takeIf { it.of > 0 }?.let { "%,d of %,d on the ladder".format(it.rungs.size, it.of) }).joinToString("  ·  "))
    }
    m.problem?.let { Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
        Text((if (m.waiting > 0) (if (m.waiting == 1) "One answer isn't" else "${m.waiting} answers aren't") + " saved yet. " else "") + "$it.", color = Ink.bad); Press("Try again", m::again, Modifier.remembered(page, "again")) } }
    if (p != null) Row(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
        Side(a, api, page, m, p.left, Says.Left, menus.open == null); Side(a, api, page, m, p.right, Says.Right, menus.open == null)
    } else if (!m.loading && m.problem == null) Dim("You picked between all there are.", Modifier.padding(vertical = 40.dp))
    // From either side Down comes to the same answer, not to whichever button is below.
    val first = remember { FocusRequester() }
    Row(Modifier.fillMaxWidth().focusProperties { onEnter = { if (requestedFocusDirection == FocusDirection.Down) runCatching { first.requestFocus() } } }.focusGroup(), Arrangement.spacedBy(12.dp, Alignment.CenterHorizontally)) {
        if (p != null) { Press("Both the same", { m.give(Says.Tie) }, Modifier.focusRequester(first).remembered(page, "tie")); Press("Not now", { m.give(Says.Later) }, Modifier.remembered(page, "later")) }
        val undo = @Composable { Press("Undo", m::undo, Modifier.alpha(if (m.undoable) 1f else .5f).remembered(page, "undo")) }
        // Always there, as it would take the focus along when it goes.
        if (p != null) undo()
        Press(if (m.fresh) "New faces first" else "Mixed", { menus.open = Menu("Who comes up", listOf(Option("Mixed", !m.fresh) { m.freshly(false) }, Option("New faces first", m.fresh) { m.freshly(true) })) }, Modifier.remembered(page, "mode"))
        if (l != null && l.rungs.isNotEmpty()) Press("Ladder", { menus.open = Menu("Best first, by your picks. OK shows the scenes", l.rungs.mapIndexed { i, r -> Option("#${i + 1}  ${r.name}  ·  ${r.record}") { a.open(Thing(m.kind, r.id, r.name)) } }) }, Modifier.remembered(page, "ladder"))
        // After the last pair the first button gets the focus, and pressing OK once more must take nothing back.
        if (p == null) undo()
    }
}

@Composable private fun RowScope.Side(a: Alcova, api: Api, page: Page, m: Matching, x: PairSide, says: Says, live: Boolean) {
    val rung = m.ladder?.rungs?.firstOrNull { it.id == x.id }; val c = m.chosen; val lost = c != null && c != says && c != Says.Tie
    Surface({ m.give(says) }, Modifier.weight(1f).alpha(if (lost) .4f else 1f).semantics { contentDescription = "Pick ${x.name}" }.remembered(page, says.word, says == Says.Left), shape = ClickableSurfaceDefaults.shape(Round), scale = ClickableSurfaceDefaults.scale(focusedScale = 1.02f),
        colors = ClickableSurfaceDefaults.colors(containerColor = Ink.panel, focusedContainerColor = Ink.up, contentColor = Ink.text, focusedContentColor = Ink.text), border = ClickableSurfaceDefaults.border(focusedBorder = Border(BorderStroke(4.dp, Ink.accent), shape = Round))) {
        Column {
            Box(Modifier.fillMaxWidth().aspectRatio(16f / 9).background(Ink.up)) { Clips(api, x.scenes, live && a.asking == null, Modifier.fillMaxSize()) }
            Row(Modifier.fillMaxWidth().heightIn(min = 80.dp).padding(12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                x.picture?.let { AsyncImage(api.picture(it, 480), null, Modifier.size(if (m.kind == "performer") 42.dp else 72.dp, 56.dp).clip(round(10)), contentScale = if (m.kind == "performer") ContentScale.Crop else ContentScale.Fit) }
                Column { Text(x.name, style = Name, fontSize = 20.sp, lineHeight = 25.sp, maxLines = 1, overflow = TextOverflow.Ellipsis); Dim(rung?.let { "#${m.ladder?.place(x.id)}  ·  ${it.record}" } ?: "No picks yet", lines = 1) }
            }
        }
    }
}
