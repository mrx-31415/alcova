package io.github.mrx31415.alcova.tv

import androidx.tv.material3.Surface
import androidx.tv.material3.ClickableSurfaceDefaults
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.getValue
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items as gridItems
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Card
import io.github.mrx31415.alcova.core.Listing
import io.github.mrx31415.alcova.core.Lock
import io.github.mrx31415.alcova.core.SceneQuery
import io.github.mrx31415.alcova.core.SceneTime
import io.github.mrx31415.alcova.core.Theme
import io.github.mrx31415.alcova.core.asScene
import io.github.mrx31415.alcova.core.can
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.core.outOfTen
import io.github.mrx31415.alcova.core.Paged
import io.github.mrx31415.alcova.core.PersonCard
import io.github.mrx31415.alcova.shared.Order
import io.github.mrx31415.alcova.shared.PEOPLE_ORDERS
import io.github.mrx31415.alcova.shared.SCENE_ORDERS
import androidx.compose.foundation.layout.widthIn
import io.github.mrx31415.alcova.core.Profile
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.MomentPicture
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Results
import io.github.mrx31415.alcova.shared.Tab
import io.github.mrx31415.alcova.shared.round
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first

@Composable fun MainPage(a: Alcova, api: Api, page: Page.Main) = Column(Modifier.fillMaxSize()) {
    val menu = remember { FocusRequester() }; val focus = LocalFocusManager.current
    val tabs = a.tabs; val at = tabs.indexOf(a.tab).coerceAtLeast(0)
    // The web app's bar: the name, and the pages.
    Row(Modifier.padding(start = Edge - 20.dp, end = Edge - 20.dp, top = 20.dp, bottom = 10.dp).fillMaxWidth().clip(round(26)).background(Ink.glass).border(1.dp, Ink.line, round(26)).padding(start = 20.dp, end = 8.dp, top = 6.dp, bottom = 6.dp), Arrangement.spacedBy(18.dp), Alignment.CenterVertically) {
        Logo(22)
        // Left of the pages, as having the focus opens one: from Home it is one press away, and no page opens on the way.
        if (a.moods.moods.isNotEmpty() || (a.profiles?.profiles?.size ?: 0) > 1) MoodButton(a, page)
        // Up goes to the page one is on, not to whichever name is above: having the focus is what opens a page.
        Pills(tabs.map { if (it == Tab.Settings && a.update.found != null) "${it.label}  •" else it.label }, at, { a.tab = tabs[it] }, page, "tab", Modifier.otherwise(page), menu)
    }
    val open: (Card) -> Unit = { a.go(Page.Scene(it.asScene())) }
    // Far down a list the menu is a long way up. So Left goes there when nothing is further to the left.
    Box(Modifier.onKeyEvent { e ->
        if (e.key != Key.DirectionLeft || e.type != KeyEventType.KeyDown) false
        else { if (!focus.moveFocus(FocusDirection.Left) && e.nativeKeyEvent.repeatCount == 0) runCatching { menu.requestFocus() }; true }
    }) {
        key(a.tab) {
            when (a.tab) {
                Tab.Home -> Home(a, api, page, open)
                Tab.Scenes -> Column {
                    Above("Scenes", a.scenes?.total, page, "scenes", a.sceneFilters.map { it.first }, a.sceneFilter, SCENE_ORDERS, a.sceneOrder, a::scenesBy)
                    a.scenes?.let { Grid(a, it, api, page, "scenes", if (a.sceneFilter == null) "No scenes yet" else "Nothing fits this filter", open) }
                }
                Tab.People -> Column {
                    Above("Performers", a.people?.total, page, "people", a.peopleFilters.map { it.first }, a.peopleFilter, PEOPLE_ORDERS, a.peopleOrder, a::peopleBy)
                    a.people?.let { People(a, it, api, page) }
                }
                Tab.Search -> Column {
                    Field(a.typed, { a.typed = it }, "Title, performer, studio or tag", a::search, Modifier.padding(horizontal = Edge, vertical = 6.dp).width(480.dp)
                        // Or the keyboard would open on the way back to something that was found.
                        .focusProperties { canFocus = page.wanted == null || page.wanted == "search" }.remembered(page, "search"), action = ImeAction.Search)
                    LaunchedEffect(a.typed) { delay(200); a.search() }
                    a.wrongSearch?.let { Text("$it.", Modifier.padding(horizontal = Edge, vertical = 8.dp), color = Ink.bad) }
                    a.found?.let { Found(a, api, page, it, open) }
                }
                // A card for each, as for the ways to compare two.
                Tab.Plugins -> LazyVerticalGrid(GridCells.Fixed(3), Modifier.fillMaxSize().testTag("plugins"), contentPadding = PaddingValues(Edge, 12.dp, Edge, Edge), horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    gridItems(a.plugins, { it.id }) { p -> Tile(p.name, p.about, Icons.of(p.icon), { a.plugin(p) }, Modifier.remembered(page, "plugin-${p.id}")) }
                }
                Tab.Settings -> Column(Modifier.verticalScroll(rememberScrollState()).padding(vertical = 12.dp), Arrangement.spacedBy(14.dp)) {
                    Looks(a, page)
                    Column(Modifier.padding(horizontal = Edge), Arrangement.spacedBy(14.dp)) {
                        Heading(a.me?.let { "Signed in as ${it.name}" } ?: "Alcova")
                        Dim("${Api.origin(api.base)}\nThis device is called “${a.device}”.")
                        a.profiles?.takeIf { it.profiles.size > 1 }?.let { all ->
                            val menus = LocalMenus.current
                            Dim("It is in the profile “${all.now?.name ?: ""}”.")
                            Press("Switch profile", { menus.open = Menu("Profile for this device. It stays in it until you switch again", all.profiles.map { p -> Option(p.name, p.id == all.current, p.icon?.let(MoodIcons::of) ?: MoodIcons.PERSON) { a.profile(p.id) } }) }, Modifier.remembered(page, "profile"))
                        }
                        val u = a.update; val part = u.part
                        Dim("Alcova for TV ${u.version}" + (u.found?.let { ". Version ${it.version} is out" } ?: "") + (u.note?.let { ". $it" } ?: ""))
                        if (u.own) Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            u.found?.let { Press(if (part != null) "Downloading, ${(part * 100).toInt()}%" else "Install ${it.version}", u::install, Modifier.remembered(page, "install"), strong = true) }
                            Press("Look for new versions: " + if (u.on) "on" else "off", { u.turn(!u.on) }, Modifier.remembered(page, "look"))
                        }
                        Dim(if (a.locked) "Alcova asks for your code whenever it is opened." else "A code of arrows or digits can keep children out. If you forget it, only clearing Alcova's data in this device's own settings helps.")
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            Press(if (a.locked) "Change the code" else "Lock with a code", a::newCode, Modifier.remembered(page, "lock"))
                            if (a.locked) Press("Remove the lock", a::unlock)
                        }
                        if (api.token != null) Press("Sign out", a::signOut, Modifier.remembered(page, "out"))
                        Press("Another server", a::otherServer, Modifier.remembered(page, "server"))
                    }
                }
            }
        }
    }
}

/** Who is watching, if there are several profiles, and which mood everything follows. With neither there is nothing to choose, and they are made in a browser.
 *  A profile is only its icon here, as its name took too much of the bar: the list has it. */
@Composable private fun MoodButton(a: Alcova, page: Page) {
    val menus = LocalMenus.current; val now = a.moods.now; val all = a.profiles?.takeIf { it.profiles.size > 1 }; val me = all?.now
    fun face(p: Profile) = p.icon?.let(MoodIcons::of) ?: MoodIcons.PERSON
    val who = all?.profiles.orEmpty().mapIndexed { i, p -> Option(p.name, p.id == all?.current, face(p), if (i == 0) "Profile" else null) { a.profile(p.id) } }
    val moods = if (a.moods.moods.isEmpty()) emptyList() else listOf(Option("No mood", now == null, MoodIcons.NONE, if (all != null) "Mood, until tomorrow morning" else null) { a.mood(null) }) + a.moods.moods.filter { it.scenes != null }.map { m -> Option(m.name, m.id == now?.id, MoodIcons.of(m.icon)) { a.mood(m.id) } }
    Surface({ menus.open = Menu(if (all != null) "Make and change them in a browser" else "Mood, until tomorrow morning. Make and change them in a browser", who + moods) },
        Modifier.testTag("mood").remembered(page, "mood").semantics { contentDescription = listOfNotNull(me?.let { "Profile: ${it.name}" }, now?.let { "Mood: ${it.name}" }).joinToString().ifEmpty { "Mood" } }, shape = ClickableSurfaceDefaults.shape(round(20)), scale = ClickableSurfaceDefaults.scale(focusedScale = 1f),
        colors = ClickableSurfaceDefaults.colors(containerColor = if (now == null) Color.Transparent else Ink.up, contentColor = if (now == null) Ink.dim else Ink.accent, focusedContainerColor = Ink.accent, focusedContentColor = Ink.on)) {
        Row(Modifier.padding(horizontal = 12.dp, vertical = 7.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Drawn(if (now == null && me != null) face(me) else MoodIcons.of(now?.icon), Modifier.size(20.dp))
            if (now != null || me == null) Text(now?.name ?: "Mood", Modifier.widthIn(max = 120.dp), fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** The themes of the web app. Each card wears its own colours, and OK puts them on everything. */
@Composable private fun Looks(a: Alcova, page: Page) = Column {
    Row(Modifier.padding(horizontal = Edge), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        Heading("Theme"); Dim(a.theme.hint, Modifier.weight(1f))
        Press(if (a.light) "Light" else "Dark", { a.wear(l = !a.light) }, Modifier.remembered(page, "light").semantics { contentDescription = "Dark or light, now " + if (a.light) "light" else "dark" })
    }
    val list = rememberLazyListState((Theme.all.indexOf(a.theme) - 1).coerceAtLeast(0))
    LazyRow(Modifier.testTag("themes"), list, contentPadding = PaddingValues(horizontal = Edge, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        itemsIndexed(Theme.all, { _, t -> t.id }) { _, t ->
            val c = if (a.light) t.light else t.dark
            PictureCard(t.name, if (t == a.theme) "In use" else t.group, Modifier.width(132.dp).remembered(page, "theme-${t.id}"), 16f / 9, { a.wear(t) }) {
                Column(Modifier.fillMaxSize().background(Color(c.bg)).padding(12.dp), Arrangement.SpaceBetween) {
                    Box(Modifier.width(64.dp).height(8.dp).background(Color(c.text), CircleShape))
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) { for (x in listOf(c.accent, c.second, c.up)) Box(Modifier.size(20.dp).background(Color(x), CircleShape)) }
                }
            }
        }
    }
}

/** By kind, as in the web app. Whatever there is none of is left out. */
@Composable private fun Found(a: Alcova, api: Api, page: Page, r: Results, open: (Card) -> Unit) = key(r) {
    val menus = LocalMenus.current
    val h = r.hits; val scenes: (Int) -> String = { if (it == 1) "1 scene" else "%,d scenes".format(it) }
    if (h.performers.isEmpty() && h.tags.isEmpty() && h.studios.isEmpty() && h.scenes.total == 0 && (r.moments?.total ?: 0) == 0) Dim("Nothing found for “${r.asked}”.", Modifier.padding(horizontal = Edge, vertical = 16.dp))
    LazyColumn(Modifier.testTag("found"), contentPadding = PaddingValues(top = 10.dp, bottom = Edge), verticalArrangement = Arrangement.spacedBy(20.dp)) {
        if (h.performers.isNotEmpty()) item("performers") { Shelf("Performers") { itemsIndexed(h.performers, { _, p -> p.id }) { _, p ->
            PictureCard(p.name, scenes(p.scenes), Modifier.width(120.dp).remembered(page, "p-${p.id}"), 2f / 3, { a.person(p.id, p.name, p.picture) }) { p.picture?.let { AsyncImage(api.picture(it, 480), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) } ?: Initials(p.name, 40) }
        } } }
        for ((name, field, list) in listOf(Triple("Tags", "tags", h.tags), Triple("Studios", "studio", h.studios))) if (list.isNotEmpty()) item(field) { Shelf(name) { itemsIndexed(list, { _, t -> t.id }) { _, t ->
            Press("${t.name}  ·  %,d".format(t.scenes), { a.some(t.name, SceneQuery.with(field, t.id)) }, Modifier.remembered(page, "$field-${t.id}"))
        } } }
        if (h.scenes.total > 0) item("scenes") { Shelf("Scenes") {
            itemsIndexed(h.scenes.items, { _, c -> c.id }) { _, c -> SceneCard(api, c, Modifier.width(248.dp).remembered(page, "s-${c.id}"), open) }
            if (h.scenes.total > h.scenes.items.size) item("all") { Press("All %,d".format(h.scenes.total), { a.some("“${r.asked}”", SceneQuery(q = r.asked)) }, Modifier.padding(top = 50.dp).remembered(page, "all")) }
        } }
        val m = r.moments?.items.orEmpty()
        if (m.isNotEmpty()) item("moments") { Shelf("Moments") { itemsIndexed(m, { _, x -> x.id }) { _, x ->
            // Back goes to its scene, as that is where it is from.
            PictureCard(x.title, "${time(x.seconds)}  ·  ${x.scene.title}", Modifier.width(210.dp).remembered(page, "m-${x.id}"), 16f / 9, { open(x.scene); a.go(Page.Play(x.scene.id, x.seconds)) }, offered(a, "moment", x.title) { SceneTime.of(x.scene.id, x.seconds, x.end) }?.let { m -> { menus.open = m } }) { MomentPicture(api, x.id, null, 0f, cover = x.scene.cover) }
        } } }
    }
}

@Composable fun SomePage(a: Alcova, api: Api, page: Page.Some) = Column(Modifier.fillMaxSize().padding(top = 32.dp)) {
    Title(page.title, page.list.total, Modifier.padding(horizontal = Edge))
    Grid(a, page.list, api, page, "some", "No scenes", { a.go(Page.Scene(it.asScene())) }, first = true)
}

@Composable private fun Home(a: Alcova, api: Api, page: Page, open: (Card) -> Unit) {
  val list = rememberLazyListState(); val any = !a.unfinished.isNullOrEmpty(); val built = maxOf(built(page, "new-", 1), built(page, "row-", 1))
  // What comes in above would stay out of sight. Someone further down, or coming back to there, stays.
  LaunchedEffect(any) { if (any && listOf("new-", "row-").none { page.focus?.startsWith(it) == true }) list.scrollToItem(0) }
  LazyColumn(state = list, contentPadding = PaddingValues(top = 10.dp, bottom = Edge), verticalArrangement = Arrangement.spacedBy(22.dp)) {
    a.problem?.let { p -> item("problem") { Row(Modifier.padding(horizontal = Edge), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) { Text("$p.", color = Ink.bad); Press("Try again", a::refresh) } } }
    val on = a.unfinished.orEmpty()
    if (on.isNotEmpty()) item("on") { Shelf("Continue watching") { itemsIndexed(on, { _, c -> c.id }) { _, c -> SceneCard(api, c, Modifier.width(248.dp).remembered(page, "on-${c.id}"), open) } } }
    val new = a.newest
    if (new != null && built > 1) item("new") { Shelf("Added last") {
        items(minOf(new.total ?: 5, new.query.limit), { it }) { i -> LaunchedEffect(i, new[i] != null) { a.ahead(new, i + 4..i + 9) }; SceneCard(api, new[i], Modifier.width(248.dp).remembered(page, "new-$i"), open) }
    } }
    // The row is part of the key, as a scene can be in several.
    for (r in a.rows.take(maxOf(0, built - 2))) item("row-${r.id}") { Shelf(r.name) {
        itemsIndexed(r.scenes, { _, c -> c.id }) { i, c -> LaunchedEffect(i) { a.ahead(i + 4..i + 9) { r.scenes.getOrNull(it) } }; SceneCard(api, c, Modifier.width(248.dp).remembered(page, "row-${r.id}-${c.id}"), open, r.why[c.id]) }
        if (r.total > r.scenes.size) item("all") { Press("All %,d".format(r.total), { a.all(r) }, Modifier.padding(top = 50.dp).remembered(page, "row-${r.id}-all")) }
    } }
    if (new?.total == 0) item("none") { Dim("No scenes yet. Add folders with videos in Alcova's settings, in a browser.", Modifier.padding(horizontal = Edge)) }
  }
}
@Composable fun Shelf(name: String, about: String = "", content: androidx.compose.foundation.lazy.LazyListScope.() -> Unit) = Column {
    Row(Modifier.padding(start = Edge, end = Edge, bottom = 4.dp), Arrangement.spacedBy(14.dp), Alignment.Bottom) { Heading(name); if (about.isNotEmpty()) Dim(about, lines = 1) }
    // Room above for a card that grows when it has the focus.
    LazyRow(contentPadding = PaddingValues(horizontal = Edge, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(20.dp), content = content)
}

/** How many of these to draw by now: one row more with every frame. All at once would hold up the screen, such as the light that moves along the menu.
 *  Someone who comes back to one of them finds everything where it was. */
@Composable fun built(page: Page, key: String, row: Int): Int {
    var n by remember { mutableIntStateOf(if (page.focus?.startsWith(key) == true) Int.MAX_VALUE else row) }
    LaunchedEffect(Unit) { while (n < 8 * row) { withFrameNanos {}; n += row }; n = Int.MAX_VALUE }
    return n
}

/** The name of a list, with a filter and an order to choose. */
@Composable private fun Above(name: String, count: Int?, page: Page, key: String, filters: List<String>, filter: String?, orders: List<Order>, order: Order?, by: (String?, Order?) -> Unit) = Row(Modifier.padding(horizontal = Edge, vertical = 6.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
    val menus = LocalMenus.current
    // Beside the name, so that Down from the menu comes here first.
    Title(name, count, Modifier.padding(end = 10.dp))
    Press("Filter: ${filter ?: "none"}", { menus.open = Menu("Filters you save in a browser are here too", listOf(Option("No filter", filter == null) { by(null, order) }) + filters.map { f -> Option(f, f == filter) { by(f, if (f == filter) order else null) } }) }, Modifier.widthIn(max = 380.dp).remembered(page, "$key-filter"), strong = filter != null)
    Press("Order: ${order?.label ?: "the filter’s"}", { menus.open = Menu("Order", (if (filter != null) listOf(Option("The filter’s own", order == null) { by(filter, null) }) else emptyList()) + orders.map { o -> Option(o.label, o == order) { by(filter, o) } }) }, Modifier.remembered(page, "$key-order"))
}

@Composable private fun People(a: Alcova, l: Paged<PersonCard>, api: Api, page: Page) = key(l) {
    val built = built(page, "people-", 6)
    LaunchedEffect(l) { l.need(0) }
    l.problem?.let { Row(Modifier.padding(horizontal = Edge, vertical = 8.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) { Text("$it.", color = Ink.bad); Press("Try again", { l.need(0) }) } }
    if (l.total == 0) Dim("Nobody here.", Modifier.padding(horizontal = Edge, vertical = 16.dp))
    LazyVerticalGrid(GridCells.Fixed(6), Modifier.fillMaxWidth().testTag("people"), contentPadding = PaddingValues(start = Edge, end = Edge, top = 12.dp, bottom = Edge), horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        items(minOf(built, l.total ?: if (l.problem == null) 12 else 0), { it }) { i -> LaunchedEffect(i, l[i] != null) { l.need(i) }; val p = l[i]
            PictureCard(p?.name ?: "", p?.let { listOfNotNull("♥\uFE0E".takeIf { _ -> it.my.favorite }, it.my.rating?.let { r -> "★ ${outOfTen(r)}" }, many(it.scenes)).joinToString("  ") } ?: "", Modifier.remembered(page, "people-$i"), 2f / 3, { p?.let { a.person(it.id, it.name, it.picture) } }) { if (p != null) p.picture?.let { AsyncImage(api.picture(it, 480), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) } ?: Initials(p.name, 40) }
        }
    }
}
fun many(scenes: Int) = if (scenes == 1) "1 scene" else "%,d scenes".format(scenes)

@Composable fun Grid(a: Alcova, l: Listing, api: Api, page: Page, name: String, none: String, open: (Card) -> Unit, first: Boolean = false) = key(l) {
    val built = built(page, "$name-", 4)
    LaunchedEffect(l) { l.need(0) }
    l.problem?.let { Row(Modifier.padding(horizontal = Edge, vertical = 8.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) { Text("$it.", color = Ink.bad); Press("Try again", { l.need(0) }) } }
    if (l.total == 0) Dim("$none.", Modifier.padding(horizontal = Edge, vertical = 16.dp))
    LazyVerticalGrid(GridCells.Fixed(4), Modifier.fillMaxWidth().testTag(name), contentPadding = PaddingValues(start = Edge, end = Edge, top = 12.dp, bottom = Edge), horizontalArrangement = Arrangement.spacedBy(20.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
        items(minOf(built, l.total ?: if (l.problem == null) 8 else 0), { it }) { i -> LaunchedEffect(i, l[i] != null) { l.need(i); a.ahead(l, i + 12..i + 23) }; Box { SceneCard(api, l[i], Modifier.remembered(page, "$name-$i", first && i == 0), open) } }
    }
}
