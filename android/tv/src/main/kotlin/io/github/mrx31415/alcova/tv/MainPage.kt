package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Tab as TabButton
import androidx.tv.material3.TabRow
import androidx.tv.material3.Text
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Card
import io.github.mrx31415.alcova.core.Listing
import kotlinx.coroutines.delay

private val ORDERS = listOf(Triple("Newest date", "date", true), Triple("Added last", "created_at", true), Triple("Title", "title", false), Triple("Longest", "duration", true), Triple("Random", "random", false))

@Composable fun MainPage(a: Alcova, api: Api, page: Page.Main) = Column(Modifier.fillMaxSize()) {
    TabRow(a.tab.ordinal, Modifier.otherwise(page).padding(start = Edge - 12.dp, top = 24.dp, bottom = 12.dp)) {
        for (t in Tab.entries) TabButton(a.tab == t, { a.tab = t }, Modifier.testTag("tab-${t.name}").remembered(page, "tab-${t.name}", t == a.tab)) { Text(t.label, Modifier.padding(horizontal = 18.dp, vertical = 8.dp), fontSize = 16.sp) }
    }
    val open: (Card) -> Unit = { a.go(Page.Scene(it.id, it.title)) }
    key(a.tab) {
        when (a.tab) {
            Tab.Home -> Home(a, api, page, open)
            Tab.Scenes -> Column {
                Row(Modifier.padding(horizontal = Edge, vertical = 6.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                    for ((label, sort, desc) in ORDERS) Press(label, { a.sorted(sort, desc) }, Modifier.remembered(page, "sort-$sort"), strong = a.scenes?.query?.sort == sort)
                }
                a.scenes?.let { Grid(a, it, api, page, "scenes", "No scenes yet", open) }
            }
            Tab.Search -> Column {
                Field(a.typed, { a.typed = it }, "Title, performer, studio or tag", a::search, Modifier.padding(horizontal = Edge, vertical = 6.dp).width(480.dp).remembered(page, "search"), action = ImeAction.Search)
                LaunchedEffect(a.typed) { delay(350); a.search() }
                a.found?.let { Grid(a, it, api, page, "found", "Nothing found for “${it.query.q}”", open) }
            }
            Tab.Settings -> Column(Modifier.padding(horizontal = Edge, vertical = 12.dp), Arrangement.spacedBy(14.dp)) {
                Heading(a.person?.let { "Signed in as $it" } ?: "Alcova")
                Dim("${Api.origin(api.base)}\nThis device is called “${a.device}”.\nAlcova for TV ${androidx.compose.ui.platform.LocalContext.current.let { it.packageManager.getPackageInfo(it.packageName, 0).versionName }}")
                if (api.token != null) Press("Sign out", a::signOut, Modifier.remembered(page, "out"))
                Press("Another server", a::otherServer, Modifier.remembered(page, "server"))
            }
        }
    }
}

@Composable private fun Home(a: Alcova, api: Api, page: Page, open: (Card) -> Unit) {
  val list = rememberLazyListState(); val any = !a.unfinished.isNullOrEmpty()
  // What comes in above would stay out of sight.
  LaunchedEffect(any) { if (any && page.focus?.startsWith("new-") != true) list.scrollToItem(0) }
  LazyColumn(state = list, contentPadding = PaddingValues(bottom = Edge), verticalArrangement = Arrangement.spacedBy(26.dp)) {
    a.problem?.let { p -> item("problem") { Row(Modifier.padding(horizontal = Edge), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) { Text("$p.", color = Ink.bad); Press("Try again", a::refresh) } } }
    val on = a.unfinished.orEmpty()
    if (on.isNotEmpty()) item("on") { Shelf("Continue watching") { itemsIndexed(on, { _, c -> c.id }) { _, c -> SceneCard(api, c, Modifier.width(248.dp).remembered(page, "on-${c.id}"), open) } } }
    val new = a.newest
    if (new != null) item("new") { Shelf("Added last") {
        items(minOf(new.total ?: 5, new.query.limit), { it }) { i -> LaunchedEffect(i, new[i] != null) { a.ahead(new, i + 4..i + 9) }; SceneCard(api, new[i], Modifier.width(248.dp).remembered(page, "new-$i"), open) }
    } }
    if (new?.total == 0) item("none") { Dim("No scenes yet. Add folders with videos in Alcova's settings, in a browser.", Modifier.padding(horizontal = Edge)) }
  }
}
@Composable private fun Shelf(name: String, content: androidx.compose.foundation.lazy.LazyListScope.() -> Unit) = Column {
    Heading(name, Modifier.padding(start = Edge, bottom = 4.dp))
    // Room above for a card that grows when it has the focus.
    LazyRow(contentPadding = PaddingValues(horizontal = Edge, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(20.dp), content = content)
}

@Composable private fun Grid(a: Alcova, l: Listing, api: Api, page: Page, name: String, none: String, open: (Card) -> Unit) = key(l) {
    LaunchedEffect(l) { l.need(0) }
    l.problem?.let { Row(Modifier.padding(horizontal = Edge, vertical = 8.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) { Text("$it.", color = Ink.bad); Press("Try again", { l.need(0) }) } }
    if (l.total == 0) Dim("$none.", Modifier.padding(horizontal = Edge, vertical = 16.dp))
    LazyVerticalGrid(GridCells.Fixed(4), Modifier.fillMaxWidth().testTag(name), contentPadding = PaddingValues(start = Edge, end = Edge, top = 12.dp, bottom = Edge), horizontalArrangement = Arrangement.spacedBy(20.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
        items(l.total ?: if (l.problem == null) 8 else 0, { it }) { i -> LaunchedEffect(i, l[i] != null) { l.need(i); a.ahead(l, i + 12..i + 23) }; Box { SceneCard(api, l[i], Modifier.remembered(page, "$name-$i"), open) } }
    }
}
