package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.asScene
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Page
import kotlinx.coroutines.delay

/** Everything of one plugin together: the lists it made for someone, its pages to read, and those where one chooses. */
@Composable fun PluginPage(a: Alcova, api: Api, page: Page.Plugin) = Column(Modifier.fillMaxSize().padding(top = 32.dp).testTag("plugin"), Arrangement.spacedBy(8.dp)) {
    // Its pages come and go with what it made.
    val p = a.plugins.firstOrNull { it.id == page.of.id } ?: page.of
    val parts = listOfNotNull("For you".takeIf { p.lister }) + p.pages.map { it.name }; val at = page.part.coerceIn(0, maxOf(0, parts.size - 1))
    Row(Modifier.fillMaxWidth().padding(horizontal = Edge), Arrangement.spacedBy(24.dp), Alignment.CenterVertically) {
        Title(p.name)
        if (parts.isNotEmpty()) Pills(parts, at, { page.part = it }, page, "part")
        p.screens.forEachIndexed { i, s -> Press(s.name, { a.screen(s) }, Modifier.remembered(page, "screen-${s.id}", parts.isEmpty() && i == 0)) }
    }
    key(at) { if (p.lister && at == 0) Lists(a, api, page) else p.pages.getOrNull(at - if (p.lister) 1 else 0)?.let { MadePart(a, api, page, it, false) } }
}

@Composable private fun Lists(a: Alcova, api: Api, page: Page) = LazyColumn(Modifier.fillMaxSize().testTag("lists"), contentPadding = PaddingValues(top = 8.dp, bottom = Edge), verticalArrangement = Arrangement.spacedBy(20.dp)) {
    val by = a.lister
    if (by != null && by.state != "ready") item("state") {
        // While the first lists are made, it looks now and then.
        LaunchedEffect(by.state) { while (by.state == "building") { delay(5000); a.refresh() } }
        Column(Modifier.padding(horizontal = Edge), Arrangement.spacedBy(10.dp)) { when (by.state) {
            "off" -> { Heading("${by.name} can make lists for you"); Dim("It looks at what you watched, rated and marked as a favourite, and at the scenes you can see. That stays on your server, and only you see your lists."); Press("Make lists for me", { a.lists(true) }, Modifier.remembered(page, "lists"), strong = true) }
            "building" -> { Heading("${by.name} is making your first lists" + (by.done?.let { ", ${(it * 100).toInt()}%" } ?: "")); Dim("This can take a few minutes. They show here when they are ready.") }
            else -> { Heading("${by.name} couldn’t make your lists"); by.error?.let { Dim(it) }; Press("Try again", { a.lists(true) }, Modifier.remembered(page, "lists"), strong = true) }
        } }
    }
    for (r in a.rows) item("row-${r.id}") { Shelf(r.name, r.about) {
        itemsIndexed(r.scenes, { _, c -> c.id }) { i, c -> LaunchedEffect(i) { a.ahead(i + 4..i + 9) { r.scenes.getOrNull(it) } }; SceneCard(api, c, Modifier.width(248.dp).remembered(page, "row-${r.id}-${c.id}"), { a.go(Page.Scene(it.asScene())) }, r.why[c.id]) }
        if (r.total > r.scenes.size) item("all") { Press("All %,d".format(r.total), { a.all(r) }, Modifier.padding(top = 50.dp).remembered(page, "row-${r.id}-all")) }
    } }
}
