package io.github.mrx31415.alcova.phone

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Card
import io.github.mrx31415.alcova.core.Listing
import io.github.mrx31415.alcova.core.Lock
import io.github.mrx31415.alcova.core.SceneQuery
import io.github.mrx31415.alcova.core.Theme
import io.github.mrx31415.alcova.core.asScene
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.MomentPicture
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Results
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.Tab
import io.github.mrx31415.alcova.shared.small
import kotlinx.coroutines.delay

private val ORDERS = listOf(Triple("Newest date", "date", true), Triple("Added last", "created_at", true), Triple("Title", "title", false), Triple("Longest", "duration", true), Triple("Random", "random", false))
// Plugins and settings are one here, as in the menu of the web app: more than five have no room at the bottom.
private val TABS = listOf(Triple(Tab.Home, "Home", R.drawable.home), Triple(Tab.Scenes, "Scenes", R.drawable.scenes), Triple(Tab.Performers, "Performers", R.drawable.people), Triple(Tab.Search, "Search", R.drawable.search), Triple(Tab.Settings, "Menu", R.drawable.menu))
fun count(n: Int) = if (n == 1) "1 scene" else "%,d scenes".format(n)

@Composable fun MainPage(a: Alcova, api: Api) = Scaffold(containerColor = Color.Transparent, contentColor = Ink.text, bottomBar = {
    // Large text has no room here beyond this, and would break in the middle of a word.
    val scale = LocalDensity.current.fontScale; val small = 12.sp * (minOf(scale, 1.2f) / scale)
    NavigationBar(containerColor = Ink.panel.copy(alpha = .88f)) { for ((t, name, sign) in TABS) NavigationBarItem(a.tab == t, { a.tab = t }, { BadgedBox({ if (t == Tab.Settings && a.update.found != null) Badge() }) { Icon(painterResource(sign), null) } }, Modifier.testTag("tab-${t.name}"), label = { Text(name, fontSize = small, maxLines = 1, softWrap = false) }) }
}) { room ->
    val open: (Card) -> Unit = { a.go(Page.Scene(it.asScene())) }
    // Each tab stays where it was scrolled to.
    val kept = rememberSaveableStateHolder()
    Box(Modifier.padding(room).consumeWindowInsets(room)) { kept.SaveableStateProvider(a.tab.name) { when (a.tab) {
        Tab.Home -> Home(a, api, open)
        Tab.Scenes -> Column {
            LazyRow(contentPadding = PaddingValues(horizontal = Side, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) { items(ORDERS) { (label, sort, desc) -> FilterChip(a.scenes?.query?.sort == sort, { a.sorted(sort, desc) }, { Text(label) }) } }
            a.scenes?.let { Grid(a, it, api, "No scenes yet", open) }
        }
        Tab.Search -> Column {
            val focus = LocalFocusManager.current
            Field(a.typed, { a.typed = it }, "Title, performer, studio or tag", { a.search(); focus.clearFocus() }, Modifier.padding(horizontal = Side, vertical = 6.dp), action = ImeAction.Search)
            LaunchedEffect(a.typed) { delay(200); a.search() }
            a.wrongSearch?.let { Text("$it.", Modifier.padding(horizontal = Side), color = Ink.bad) }
            a.found?.let { Hits(a, api, it, open) }
        }
        Tab.Performers -> PeopleTab(a, api)
        Tab.Plugins, Tab.Settings -> Settings(a, api)
    } } }
}

@Composable private fun Shelf(name: String, content: LazyListScope.() -> Unit) = Column { Heading(name, Modifier.padding(start = Side, bottom = 8.dp)); LazyRow(contentPadding = PaddingValues(horizontal = Side), horizontalArrangement = Arrangement.spacedBy(12.dp), content = content) }

@Composable private fun Home(a: Alcova, api: Api, open: (Card) -> Unit) = LazyColumn(contentPadding = PaddingValues(vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(22.dp)) {
    a.problem?.let { p -> item("problem") { Trouble(p, a::refresh) } }
    val on = a.unfinished.orEmpty(); val w = Modifier.width(220.dp); val new = a.newest
    if (on.isNotEmpty()) item("on") { Shelf("Continue watching") { items(on, { it.id }) { SceneCard(api, it, w, null, open) } } }
    if (new != null) item("new") { Shelf("Added last") { items(minOf(new.total ?: 5, new.query.limit), { it }) { i -> LaunchedEffect(i, new[i] != null) { a.ahead(new, i + 2..i + 6) }; SceneCard(api, new[i], w, null, open) } } }
    for (r in a.rows) item("row-${r.id}") { Shelf(r.name) { items(r.scenes, { it.id }) { SceneCard(api, it, w, r.why[it.id], open) }; if (r.total > r.scenes.size) item("all") { Press("All %,d".format(r.total), { a.all(r) }, Modifier.padding(top = 38.dp)) } } }
    if (new?.total == 0) item("none") { Dim("No scenes yet. Add folders with videos in Alcova's settings, in a browser.", Modifier.padding(horizontal = Side)) }
}

@Composable fun Grid(a: Alcova, l: Listing, api: Api, none: String, open: (Card) -> Unit, head: (@Composable () -> Unit)? = null) = key(l) {
    LaunchedEffect(l) { l.need(0) }
    l.problem?.let { Trouble(it) { l.need(0) } }
    if (l.total == 0) Dim("$none.", Modifier.padding(Side))
    // Two beside each other on a phone, and more on a tablet or on its side.
    LazyVerticalGrid(GridCells.Adaptive(160.dp), Modifier.testTag("grid"), contentPadding = PaddingValues(start = Side, end = Side, top = 6.dp, bottom = 32.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        if (head != null) item(span = { GridItemSpan(maxLineSpan) }) { head() }
        items(l.total ?: if (l.problem == null) 8 else 0, { it }) { i -> LaunchedEffect(i, l[i] != null) { l.need(i); a.ahead(l, i + 8..i + 15) }; SceneCard(api, l[i], onClick = open) }
    }
}
@Composable fun SomePage(a: Alcova, api: Api, page: Page.Some) = Over(page.title, { a.back() }, page.list.total?.let(::count)) { Grid(a, page.list, api, "No scenes", { a.go(Page.Scene(it.asScene())) }) }

/** By kind, as in the web app. Whatever there is none of is left out. */
@Composable private fun Hits(a: Alcova, api: Api, r: Results, open: (Card) -> Unit) = key(r) {
    val h = r.hits; val m = r.moments?.items.orEmpty()
    if (h.performers.isEmpty() && h.tags.isEmpty() && h.studios.isEmpty() && h.scenes.total == 0 && m.isEmpty()) Dim("Nothing found for “${r.asked}”.", Modifier.padding(Side))
    LazyColumn(Modifier.imePadding(), contentPadding = PaddingValues(vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
        if (h.performers.isNotEmpty()) item("performers") { Shelf("Performers") { items(h.performers, { it.id }) { p -> PictureCard(p.name, count(p.scenes), Modifier.width(104.dp), 2f / 3, { a.person(p.id, p.name) }) { p.picture?.let { AsyncImage(api.picture(it, 480), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) } } } } }
        for ((name, field, list) in listOf(Triple("Tags", "tags", h.tags), Triple("Studios", "studio", h.studios))) if (list.isNotEmpty()) item(field) { Shelf(name) { items(list, { it.id }) { t -> Press("${t.name}  ·  %,d".format(t.scenes), { a.some(t.name, SceneQuery.with(field, t.id)) }) } } }
        if (h.scenes.total > 0) item("scenes") { Shelf("Scenes") { items(h.scenes.items, { it.id }) { SceneCard(api, it, Modifier.width(220.dp), null, open) }; if (h.scenes.total > h.scenes.items.size) item("all") { Press("All %,d".format(h.scenes.total), { a.some("“${r.asked}”", SceneQuery(q = r.asked)) }, Modifier.padding(top = 38.dp)) } } }
        if (m.isNotEmpty()) item("moments") { Shelf("Moments") { items(m, { it.id }) { x -> PictureCard(x.title, "${time(x.seconds)}  ·  ${x.scene.title}", Modifier.width(180.dp), 16f / 9, { open(x.scene); a.go(Page.Play(x.scene.id, x.seconds)) }) { MomentPicture(api, x.id, null, 0f, cover = x.scene.cover) } } } }
    }
}

@Composable private fun Settings(a: Alcova, api: Api) = Column(Modifier.verticalScroll(rememberScrollState()).padding(vertical = 16.dp), Arrangement.spacedBy(14.dp)) {
    val pages = a.me?.pages.orEmpty()
    if (pages.isNotEmpty()) Column { Heading("Plugins", Modifier.padding(horizontal = Side)); for (p in pages) Column(Modifier.fillMaxWidth().clickable { a.go(Page.Made(p)) }.padding(horizontal = Side, vertical = 10.dp)) { Text(p.name, fontWeight = FontWeight.Medium); Dim(a.me?.madeBy?.firstOrNull { it.plugin == p.plugin }?.name ?: p.plugin) } }
    Row(Modifier.padding(horizontal = Side), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) { Heading("Theme", Modifier.weight(1f)); Text("Light"); Switch(a.light, { a.wear(l = it) }) }
    LazyRow(contentPadding = PaddingValues(horizontal = Side), horizontalArrangement = Arrangement.spacedBy(12.dp)) { items(Theme.all, { it.id }) { t -> val c = if (a.light) t.light else t.dark
        PictureCard(t.name, if (t == a.theme) "In use" else t.group, Modifier.width(120.dp), 16f / 9, { a.wear(t) }) { Box(Modifier.fillMaxSize().background(Color(c.bg))) { t.painting(a.light)?.let { AsyncImage(small(it, a.light), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) } }; Column(Modifier.fillMaxSize().then(if (t == a.theme) Modifier.border(3.dp, Ink.accent, Round) else Modifier).padding(12.dp), Arrangement.SpaceBetween) {
            Box(Modifier.width(56.dp).height(8.dp).background(Color(c.text), CircleShape)); Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) { for (x in listOf(c.accent, c.second, c.up)) Box(Modifier.size(18.dp).background(Color(x), CircleShape)) }
        } }
    } }
    Column(Modifier.padding(horizontal = Side), Arrangement.spacedBy(14.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) { Text("Painting behind the pages", Modifier.weight(1f)); Switch(a.painted, a::paint) }
        Heading(a.me?.let { "Signed in as ${it.name}" } ?: "Alcova"); Dim("${Api.origin(api.base)}\nThis device is called “${a.device}”.")
        val u = a.update; val part = u.part
        Dim("Alcova for Android ${u.version}" + (u.found?.let { ". Version ${it.version} is out" } ?: "") + (u.note?.let { ". $it" } ?: ""))
        if (u.own) {
            u.found?.let { Press(if (part != null) "Downloading, ${(part * 100).toInt()}%" else "Install ${it.version}", u::install, strong = true) }
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) { Text("Look for new versions", Modifier.weight(1f)); Switch(u.on, u::turn) }
        }
        Heading("Lock", Modifier.padding(top = 8.dp)); Dim(if (a.locked) "Alcova asks for your ${if (a.drawn) "pattern" else "code"} whenever it is opened." else "A code or a pattern keeps others out when they hold your phone. If you forget it, only clearing Alcova's data in the phone's settings helps.")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Press(if (a.locked && !a.drawn) "Change the code" else "Lock with a code", { a.newCode() }); Press(if (a.locked && a.drawn) "Change the pattern" else "Lock with a pattern", { a.newCode(true) })
            if (a.locked) Press("Remove the lock", a::unlock)
        }
        Heading("This phone", Modifier.padding(top = 8.dp))
        if (api.token != null) Press("Sign out", a::signOut); Press("Another server", a::otherServer)
    }
}
