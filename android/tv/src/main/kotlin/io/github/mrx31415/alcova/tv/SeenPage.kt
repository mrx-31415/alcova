package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Track
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Stretches
import io.github.mrx31415.alcova.shared.Tile
import io.github.mrx31415.alcova.shared.rememberSeeking
import io.github.mrx31415.alcova.shared.rememberTracks
import io.github.mrx31415.alcova.shared.sheet
import kotlinx.coroutines.flow.first

/** One track with its name before it. */
@Composable fun Lane(r: Track, length: Double, text: Color, empty: Color, other: Color, modifier: Modifier = Modifier, at: Double? = null, block: Int? = null) = Row(modifier.fillMaxWidth().height(26.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
    Text(r.name, Modifier.width(170.dp), color = text, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
    Stretches(r, length, text, empty, other, Modifier.weight(1f), at, block)
}

@Composable fun SeenPage(a: Alcova, api: Api, page: Page.Seen) {
    val s = page.scene; val length = s.duration ?: 0.0
    val k = rememberSeeking(api, s.id); val f = k.finds; val live = k.live; val t = rememberTracks(a, api, s.id, live)
    LazyColumn(Modifier.fillMaxSize().testTag("seen"), contentPadding = PaddingValues(vertical = Edge), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        item("head") { Column(Modifier.padding(start = Edge, end = Edge, bottom = 14.dp), Arrangement.spacedBy(10.dp)) {
            Heading(a.seeker?.name ?: "Moments"); Dim(s.title, lines = 1)
            f?.let { Text(it.says() + ".", fontSize = 16.sp) }
            if (f?.changed == true && !live) Dim("It has another version or other settings since it last looked.")
            k.problem?.let { Text("$it.", color = Ink.bad) }
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                // One button, so that it keeps the focus when it changes.
                if (a.canEdit && !s.missing) Press(k.label, k::press, Modifier.remembered(page, "look", true), strong = true)
                Press("Play", { a.go(Page.Play(s.id, 0.0)) }, Modifier.remembered(page, "play", !a.canEdit || s.missing))
            }
        } }
        val rows = t?.seen.orEmpty()
        if (rows.isNotEmpty() && length > 0) itemsIndexed(rows, { _, r -> "lane-${r.label}" }) { _, r ->
            Wide({ a.go(Page.Play(s.id, r.starts.first())) }, Modifier.remembered(page, "lane-${r.label}")) { Lane(r, length, Ink.text, Ink.up, Ink.accent, Modifier.padding(horizontal = 12.dp, vertical = 2.dp)) }
        }
        val found = f?.moments.orEmpty()
        if (found.isNotEmpty()) item("found") { Column(Modifier.padding(top = 16.dp)) {
            Heading("Found moments", Modifier.padding(start = Edge)); val sheet = sheet(api, s.sprites)
            LazyRow(contentPadding = PaddingValues(horizontal = Edge, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) { itemsIndexed(found, { _, m -> m.id }) { _, m ->
                PictureCard(m.name, time(m.seconds) + (m.sure?.let { "  ·  ${(it * 100).toInt()}% sure" } ?: ""), Modifier.width(180.dp).remembered(page, "found-${m.id}"), 16f / 9, { a.go(Page.Play(s.id, m.seconds)) }) { if (sheet != null && length > 0) Tile(sheet, (m.seconds / length).toFloat(), Modifier.fillMaxSize()) }
            } }
        } }
    }
}
