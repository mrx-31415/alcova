package io.github.mrx31415.alcova.shared

import android.app.Application
import android.os.Build
import android.provider.Settings
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.ImageRequest
import coil3.size.Size
import io.github.mrx31415.alcova.core.Agree
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Card
import io.github.mrx31415.alcova.core.Hits
import io.github.mrx31415.alcova.core.Keep
import io.github.mrx31415.alcova.core.Listing
import io.github.mrx31415.alcova.core.Lock
import io.github.mrx31415.alcova.core.Maker
import io.github.mrx31415.alcova.core.Me
import io.github.mrx31415.alcova.core.MomentPage
import io.github.mrx31415.alcova.core.DeviceCookies
import io.github.mrx31415.alcova.core.Profiles
import io.github.mrx31415.alcova.core.Moods
import io.github.mrx31415.alcova.core.MomentQuery
import io.github.mrx31415.alcova.core.MyPage
import io.github.mrx31415.alcova.core.MyScreen
import io.github.mrx31415.alcova.core.Paged
import io.github.mrx31415.alcova.core.People
import io.github.mrx31415.alcova.core.PersonCard
import io.github.mrx31415.alcova.core.Problem
import io.github.mrx31415.alcova.core.Recommender
import io.github.mrx31415.alcova.core.SavedFilter
import io.github.mrx31415.alcova.core.Row as Rowed
import io.github.mrx31415.alcova.core.Scene
import io.github.mrx31415.alcova.core.Scene as Full
import io.github.mrx31415.alcova.core.SceneQuery
import io.github.mrx31415.alcova.core.Status
import io.github.mrx31415.alcova.core.Suggestions
import io.github.mrx31415.alcova.core.Theme
import io.github.mrx31415.alcova.core.Thing
import io.github.mrx31415.alcova.core.say
import java.net.URLEncoder
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.HttpUrl
import okhttp3.OkHttpClient

/** What differs from app to app, and the connection in use. */
abstract class AlcovaApp(/** What its file is called in a release */ val file: String, val version: String, /** Where its new versions are. Null if something else sees to that, such as a store */ val releases: String?, /** Whether it draws the lists itself, so they are loaded. The web pages load their own */ val lists: Boolean = true) : Application(), SingletonImageLoader.Factory {
    /** Pictures go through it too, as they need the token. */
    @Volatile var http = OkHttpClient()
    override fun newImageLoader(context: PlatformContext): ImageLoader =
        ImageLoader.Builder(context).components { add(OkHttpNetworkFetcherFactory(callFactory = { okhttp3.Call.Factory { http.newCall(it) } })) }.build()
}

/** Where the app is before it is in. */
sealed interface Door {
    data object Opening : Door
    /** No server yet */
    data class Address(val problem: String? = null, val typed: String = "") : Door
    data class Trouble(val problem: String) : Door
    data class SignIn(val api: Api) : Door
    data class In(val api: Api) : Door
}

/** How many scenes of a list Home shows. */
private const val ROW = 20

/** What a search found, by kind. */
class Results(val asked: String, val hits: Hits, val moments: MomentPage?)

/** The code is being pressed: to open the app, or to choose one, twice. */
sealed interface Asking { data object Open : Asking; data class New(val first: String? = null, val pattern: Boolean = false) : Asking }

/** An order for a list. */
data class Order(val label: String, val sort: String, val desc: Boolean)
/** A plugin with something to open, and what that is. */
class Plugged(val id: String, val name: String, /** It makes the lists for someone */ val lister: Boolean, val pages: List<MyPage>, val screens: List<MyScreen>, val icon: String? = null, private val says: String? = null) {
    /** What it is for, or else what is in it. */
    val about get() = says ?: (listOfNotNull("Lists".takeIf { lister }) + pages.map { it.name } + screens.map { it.name }).filter { it != name }.joinToString("  ·  ")
    /** All of it is for comparing two, so it is one page. */
    val versus get() = !lister && pages.isEmpty() && screens.isNotEmpty() && screens.all { it.shape == "compare" }
}

enum class Tab(val label: String) { Home("Home"), Scenes("Scenes"), People("Performers"), Search("Search"), Plugins("Plugins"), Settings("Settings") }

/** A page. With a remote it also remembers what had the focus, so Back returns to it. */
sealed class Page {
    var focus: String? = null
    /** What had it when the page was left, until that has it again. Meanwhile the focus lands on whatever is there first. */
    var wanted by mutableStateOf<String?>(null)
    /** Goes up when what was over the page is gone, and what had the focus takes it again. */
    var returning by mutableIntStateOf(0)
    /** Something on it has the focus. */
    var held = false
    class Main : Page()
    /** What is known of it shows until the rest has come. */
    class Scene(var scene: Full) : Page()
    /** Scenes with something in common, such as a performer. */
    class Some(val title: String, val list: Listing) : Page()
    /** One performer, and their scenes. */
    class Person(val id: Long, val name: String, val picture: String?, val list: Listing) : Page() { var known by mutableStateOf<io.github.mrx31415.alcova.core.Performer?>(null) }
    /** Everything of one plugin. */
    class Plugin(val of: Plugged) : Page() { /** Which part of it shows, by its place */ var part by mutableIntStateOf(0) }
    /** Two to choose between. */
    class Compare(val now: Versus) : Page()
    /** What a plugin saw in a scene, and asking it to look. */
    class Seen(val scene: Full) : Page()
    /** A page a plugin made. */
    class Made(val of: MyPage) : Page()
    /** A page of a plugin where someone chooses. */
    class Screen(val now: Screening) : Page()
    /** Where it is changes while it plays, so it goes on there after the lock. */
    class Play(val id: Long, var at: Double) : Page()
}

val SCENE_ORDERS = listOf(Order("Newest date", "date", true), Order("Added last", "created_at", true), Order("My rating", "my.rating", true), Order("Watched last", "my.last_played", true), Order("Title", "title", false), Order("Longest", "duration", true), Order("Shortest", "duration", false), Order("Random", "random", false))
val PEOPLE_ORDERS = listOf(Order("Most scenes", "scenes", true), Order("Name", "name", false), Order("My rating", "rating", true), Order("Added last", "added", true), Order("Youngest", "age", false))
private fun test(field: String, op: String, value: JsonPrimitive) = SceneQuery(filter = buildJsonObject { put("field", field); put("op", op); put("value", value) })
private val READY = listOf("Not watched yet" to test("my.plays", "eq", JsonPrimitive(0)), "My favourites" to test("my.favorite", "eq", JsonPrimitive(true)), "With a favourite performer" to test("my.favorite_performer", "eq", JsonPrimitive(true)))

class Alcova(app: Application) : AndroidViewModel(app) {
    private val keep = Keep(app)
    var door by mutableStateOf<Door>(Door.Opening); private set
    val pages = mutableStateListOf<Page>(Page.Main())
    var tab by mutableStateOf(Tab.Home)

    /** Null until they came once. */
    var unfinished by mutableStateOf<List<Card>?>(null); private set
    var newest by mutableStateOf<Listing?>(null); private set
    var rows by mutableStateOf<List<Rowed>>(emptyList()); private set
    var scenes by mutableStateOf<Listing?>(null); private set
    var found by mutableStateOf<Results?>(null); private set
    var problem by mutableStateOf<String?>(null); private set
    var me by mutableStateOf<Me?>(null); private set
    /** The plugin that looks for moments, if one is on. */
    val seeker: Maker? get() = me?.madeBy?.firstOrNull { it.kind == "moments" }
    val canEdit get() = me?.canEdit == true
    val tabs get() = Tab.entries.filter { it != Tab.Plugins || plugins.isNotEmpty() }
    /** One line for each plugin with something to open here, as in the web app's menu. */
    val plugins: List<Plugged> get() {
        val m = me ?: return emptyList(); val lister = m.madeBy.firstOrNull { it.kind == "recommendations" }?.plugin; val screens = m.screens.filter { it.fits }
        return (listOfNotNull(lister) + m.pages.map { it.plugin } + screens.map { it.plugin }).distinct().filter(m::onTv).map { p -> val said = m.about(p); val own = screens.filter { it.plugin == p }; val pages = m.pages.filter { it.plugin == p }
            Plugged(p, said?.name ?: m.madeBy.firstOrNull { it.plugin == p }?.name ?: pages.firstOrNull()?.name ?: own.firstOrNull()?.name ?: p, p == lister, pages, own, said?.icon ?: own.firstNotNullOfOrNull { it.icon }, said?.about) }
    }
    /** The plugin that makes lists, and how far it is. */
    var lister by mutableStateOf<Recommender?>(null); private set
    var moods by mutableStateOf(Moods()); private set
    /** Theirs, and the one this device is in. Null on an older server. */
    var profiles by mutableStateOf<Profiles?>(null); private set
    /** Goes up with each change of mood or profile. What was asked for before that is no longer wanted. */
    private var turn = 0
    private var ends: Job? = null
    /** Picks are sent in this. It ends with the profile, or a pick that is still on its way would count for the next one. */
    private var comparing = child()
    private fun child() = CoroutineScope(viewModelScope.coroutineContext + SupervisorJob(viewModelScope.coroutineContext[Job]))
    /** Filters they saved, here or in a browser. */
    var saved by mutableStateOf<List<SavedFilter>>(emptyList()); private set
    var people by mutableStateOf<Paged<PersonCard>?>(null); private set
    /** The filter in use, by its name, and the order. An order of null is the filter's own. */
    var sceneFilter by mutableStateOf<String?>(null); private set
    var sceneOrder by mutableStateOf<Order?>(SCENE_ORDERS[0]); private set
    var peopleFilter by mutableStateOf<String?>(null); private set
    var peopleOrder by mutableStateOf<Order?>(PEOPLE_ORDERS[0]); private set
    var typed by mutableStateOf("")
    var wrongSearch by mutableStateOf<String?>(null); private set
    private var opening: Job? = null
    private var looking: Job? = null


    /** What this device is called in the list of signed-in devices. */
    val device: String get() = (Settings.Global.getString(getApplication<Application>().contentResolver, Settings.Global.DEVICE_NAME)?.trim()?.ifEmpty { null } ?: "${Build.MANUFACTURER} ${Build.MODEL}").filterNot(Char::isISOControl).take(60)

    fun connect(typed: String) {
        val u = Api.address(typed) ?: run { door = Door.Address("That isn't an address", typed); return }
        open(u)
    }
    fun open(to: HttpUrl? = keep.server) {
        if (to == null) { door = Door.Address(); return }
        val new = to != keep.server
        // Someone who was in before sees what there was at once. Whether that is still so is asked meanwhile.
        val already = !new && door is Door.In
        if (!already) door = Door.Opening
        opening?.cancel()
        opening = viewModelScope.launch {
            try {
                val api = api(to, if (new) null else keep.token)
                val s: Status = api.get("/status")
                if (new) keep.server(to)
                when {
                    s.needsSetup -> door = Door.Trouble("This server isn't set up yet. Do that in a browser first")
                    s.signedIn -> if (!already) enter(api)
                    else -> { keep.token(null); forget(); door = Door.SignIn(api(to, null)) }
                }
            } catch (e: CancellationException) { throw e } catch (e: Exception) {
                val why = if (e is java.io.IOException) say(e) else "There is no Alcova at that address"
                if (already) problem = why else door = if (new) Door.Address(why, Api.origin(to).removePrefix("http://")) else Door.Trouble(why)
            }
        }
    }
    private fun api(u: HttpUrl, token: String?): Api = Api(u, token, cookies = DeviceCookies(u, { keep.cookies }, { keep.cookies = it }), stranger = { viewModelScope.launch { if ((door as? Door.In)?.api?.token == token) { keep.token(null); forget(); door = Door.SignIn(api(u, null)) } } })
        .also { getApplication<AlcovaApp>().http = it.http }

    fun signedIn(from: Api, token: String) { keep.token(token); enter(api(from.base, token)) }
    private fun enter(api: Api) {
        forget()
        door = Door.In(api); keep.entered = true
        if (!getApplication<AlcovaApp>().lists) return
        unfinished = keep.last("on"); rows = keep.last("rows") ?: emptyList()
        newest = added(api, keep.last("new"))
        scenesBy(null, SCENE_ORDERS[0]); peopleBy(null, PEOPLE_ORDERS[0])
        refresh()
        me = keep.last("me")
    }
    private fun added(api: Api, before: io.github.mrx31415.alcova.core.Page?) = Listing(viewModelScope, SceneQuery(sort = "created_at", limit = 30), before, remembering("new")) { api.post("/scenes/query", it) }
    /** Keeps how a list began for the next start, unless another mood is on by then. */
    private fun remembering(name: String): (io.github.mrx31415.alcova.core.Page) -> Unit { val t = turn; return { p -> if (t == turn) later { keep.remember(name, p) } } }

    /** Everything that is listed follows. What the mood leaves out must be gone at once, also from what the next start shows first. */
    fun mood(id: Long?) {
        val api = (door as? Door.In)?.api ?: return
        if (id == moods.current) return
        viewModelScope.launch {
            try { api.mood(id); moods = moods.copy(current = id, until = null); renew(api) }
            // Home is where problems are told.
            catch (e: CancellationException) { throw e } catch (e: Exception) { tab = Tab.Home; problem = say(e) }
        }
    }
    /** Another profile is like another person at the same device: everything starts again, and nothing of the last one is kept. */
    fun profile(id: Long) {
        val api = (door as? Door.In)?.api ?: return
        if (id == profiles?.current) return
        viewModelScope.launch {
            try { api.profile(id); other(api, id) } catch (e: CancellationException) { throw e } catch (e: Exception) { tab = Tab.Home; problem = say(e) }
        }
    }
    private suspend fun other(api: Api, id: Long) { turn++; withContext(writing) { keep.clean() }; keep.profile = id; enter(api) }
    private suspend fun askProfiles(api: Api) {
        val t = turn; val now: Profiles = api.get("/me/profiles")
        if (t != turn) return
        // Removed or changed from elsewhere. What the last start left here belongs to the other one.
        val was = keep.profile; if (was != null && was != now.current) return other(api, now.current)
        keep.profile = now.current; profiles = now
    }
    private fun renew(api: Api) {
        turn++; later { keep.clean() }
        unfinished = null; rows = emptyList(); compared.clear(); looking?.cancel(); found = null
        newest = added(api, null); scenesBy(sceneFilter, sceneOrder, true); peopleBy(peopleFilter, peopleOrder)
        refresh(); search()
    }
    private suspend fun askMoods(api: Api) {
        val t = turn; val now: Moods = api.get("/me/moods")
        if (t != turn) return
        val other = now.current != moods.current && known; known = true; moods = now
        ends?.cancel()
        // It may end while the app is open.
        now.until?.let { u -> ends = viewModelScope.launch { delay((u * 1000 - System.currentTimeMillis()).coerceAtLeast(0) + 1000); try { askMoods(api) } catch (e: CancellationException) { throw e } catch (_: Exception) {} } }
        if (other) renew(api)
    }
    private var known = false
    private fun forget() { turn++; ends?.cancel(); comparing.cancel(); comparing = child(); moods = Moods(); profiles = null; known = false; pages.clear(); pages += Page.Main(); tab = Tab.Home; unfinished = null; newest = null; rows = emptyList(); scenes = null; found = null; me = null; lister = null; saved = emptyList(); people = null; compared.clear(); typed = ""; problem = null }

    fun refresh() {
        val api = (door as? Door.In)?.api ?: return; val t = turn
        // An older server has none.
        viewModelScope.launch { try { askProfiles(api) } catch (e: CancellationException) { throw e } catch (_: Exception) {} }
        viewModelScope.launch { try { askMoods(api) } catch (e: CancellationException) { throw e } catch (_: Exception) {} }
        viewModelScope.launch {
            try { val on: List<Card> = api.get("/me/continue?limit=20"); if (t != turn) return@launch; unfinished = on; problem = null; later { keep.remember("on", on) } } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) }
        }
        newest?.again(); for (p in pages) { if (p is Page.Some) p.list.again(); if (p is Page.Person) p.list.again(); if (p is Page.Screen) p.now.again(); if (p is Page.Compare) p.now.again() }
        if (tab == Tab.People) people?.again()
        viewModelScope.launch { try { val now: List<SavedFilter> = api.get("/me/filters"); if (t == turn) saved = now } catch (e: CancellationException) { throw e } catch (_: Exception) {} }
        update.look()
        // Asked again each time, as plugins come and go.
        viewModelScope.launch { try { val now: Me = api.get("/me"); if (t != turn) return@launch; me = now; if (tab !in tabs) tab = Tab.Home; later { keep.remember("me", now) } } catch (e: CancellationException) { throw e } catch (_: Exception) {} }
        viewModelScope.launch {
            // What was there stays if this fails. Continue watching says that there is no connection.
            try {
                val first = suggested(api, null, 0, ROW); if (t != turn) return@launch; lister = first.by
                // A list can be gone by the time it is asked for, and then only that one is left out.
                val all = if (first.lanes.isEmpty()) listOf(rowed(null, "For you", first)) else first.lanes.map { l -> async {
                    try { (if (l.id == first.lane) first else suggested(api, l.id, 0, ROW)).let { rowed(l.id, l.name, it, l.about) } }
                    catch (e: CancellationException) { throw e } catch (_: Problem) { null } catch (_: Exception) { rows.find { it.id == l.id } }
                } }.awaitAll().filterNotNull()
                if (t != turn) return@launch
                val full = all.filter { it.scenes.isNotEmpty() }
                if (full != rows) { rows = full; later { keep.remember("rows", full) } }
            } catch (e: CancellationException) { throw e } catch (_: Exception) {}
        }
        // While someone looks at Home, the first screens of Scenes get ready.
        viewModelScope.launch { delay(400); scenes?.let { it.again(); snapshotFlow { it[0] }.first { c -> c != null }; ahead(it, 0..15) }
            // Then those of Performers.
            people?.let { it.need(0); snapshotFlow { it[0] }.first { c -> c != null }; for (i in 0 until 18) it[i]?.picture?.let(::ahead) }
        }
    }
    /** Filters to choose from: a few that everyone has use for, and their own. */
    val sceneFilters get() = READY + saved.mapNotNull { f -> f.scenes?.let { f.name to it } }
    val peopleFilters get() = saved.filter { it.page == "performers" }.map { it.name to it.query }
    /** Null for the filter shows everything, and for the order the one the filter was saved with. */
    fun scenesBy(filter: String?, order: Order?) = scenesBy(filter, order, false)
    private fun scenesBy(filter: String?, order: Order?, fresh: Boolean) {
        val api = (door as? Door.In)?.api ?: return
        val own = sceneFilters.firstOrNull { it.first == filter }?.second; val by = if (own == null) order ?: SCENE_ORDERS[0] else order
        sceneFilter = filter.takeIf { own != null }; sceneOrder = by
        val q = (own ?: SceneQuery()).let { if (by == null) it else it.copy(sort = by.sort, desc = by.desc, seed = if (by.sort == "random") (1L..1_000_000L).random() else 0) }
        val usual = q == SceneQuery()
        scenes = Listing(viewModelScope, q, if (usual && !fresh) keep.last("scenes") else null, if (usual) remembering("scenes") else ({})) { api.post("/scenes/query", it) }
    }
    fun peopleBy(filter: String?, order: Order?) {
        val api = (door as? Door.In)?.api ?: return
        val own = peopleFilters.firstOrNull { it.first == filter }?.second; val by = if (own == null) order ?: PEOPLE_ORDERS[0] else order
        peopleFilter = filter.takeIf { own != null }; peopleOrder = by
        val q = JsonObject(own.orEmpty() + by?.let { mapOf("sort" to JsonPrimitive(it.sort), "desc" to JsonPrimitive(it.desc)) }.orEmpty() + ("limit" to JsonPrimitive(60)))
        people = Paged(viewModelScope, 60) { from -> val r: People = api.post("/performers/query", JsonObject(q + ("offset" to JsonPrimitive(from)))); r.items to r.total }
    }
    fun search() {
        val api = (door as? Door.In)?.api ?: return
        val q = typed.trim()
        if (q == found?.asked) return
        looking?.cancel()
        if (q.isEmpty()) { found = null; return }
        looking = viewModelScope.launch {
            try {
                // Shown together, or what comes later would push the rest away.
                val moments = async { try { api.post<MomentQuery, MomentPage>("/moments/query", MomentQuery(q, 12)) } catch (e: CancellationException) { throw e } catch (_: Exception) { null } }
                val hits: Hits = api.get("/search?limit=12&q=" + URLEncoder.encode(q, "UTF-8"))
                found = Results(q, hits, moments.await()); wrongSearch = null
            } catch (e: CancellationException) { throw e } catch (e: Exception) { wrongSearch = say(e) }
        }
    }

    private fun rowed(id: String?, name: String, s: Suggestions, about: String = "") = Rowed(id, name, s.total, s.page().items, s.items.mapNotNull { x -> x.reasons.say()?.let { x.scene.id to it } }.toMap(), about)
    private suspend fun suggested(api: Api, lane: String?, offset: Int, limit: Int): Suggestions = api.get("/me/for-you?offset=$offset&limit=$limit" + (lane?.let { "&lane=" + URLEncoder.encode(it, "UTF-8") } ?: ""))
    /** All of a row, on a page. */
    fun all(r: Rowed) {
        val api = (door as? Door.In)?.api ?: return
        go(Page.Some(r.name, Listing(viewModelScope, SceneQuery()) { suggested(api, r.id, it.offset, it.limit).page() }.also { it.need(0) }))
    }
    fun some(title: String, query: SceneQuery) {
        val api = (door as? Door.In)?.api ?: return
        go(Page.Some(title, Listing(viewModelScope, query) { api.post("/scenes/query", it) }.also { it.need(0) }))
    }
    fun person(id: Long, name: String, picture: String? = null) {
        val api = (door as? Door.In)?.api ?: return
        go(Page.Person(id, name, picture, Listing(viewModelScope, SceneQuery.with("performers", id)) { api.post("/scenes/query", it) }.also { it.need(0) }))
    }
    /** A plugin's own page. One that has a single thing opens that. */
    fun plugin(p: Plugged) { when {
        p.versus -> compare(p)
        !p.lister && p.pages.isEmpty() && p.screens.size == 1 -> screen(p.screens[0])
        !p.lister && p.screens.isEmpty() && p.pages.size == 1 -> go(Page.Made(p.pages[0]))
        else -> go(Page.Plugin(p))
    } }
    private val compared = HashMap<String, Versus>()
    /** It goes on where it was, as long as the app is open. */
    private fun compare(p: Plugged) { val api = (door as? Door.In)?.api ?: return; go(Page.Compare(compared.getOrPut(p.id) { Versus(comparing, api, keep, p.name, p.screens) }.also { it.place = Versus.Place.Start; it.again(); if (it.problem != null) it.look() })) }
    /** A page of an older server doesn't say beforehand that it is for this. */
    fun compare(kind: String, name: String) { val api = (door as? Door.In)?.api ?: return; back(); go(Page.Compare(compared.getOrPut("$name/$kind") { Versus(comparing, api, keep, name, emptyList(), kind) })) }
    /** Lets the plugin make lists, or not. */
    fun lists(on: Boolean) { val api = (door as? Door.In)?.api ?: return; viewModelScope.launch { try { lister = api.put<Agree, Recommender>("/me/for-you", Agree(on)); refresh() } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } } }
    /** A plugin's page, with what was chosen for it already. */
    fun screen(of: MyScreen, values: JsonObject = JsonObject(emptyMap())) {
        val api = (door as? Door.In)?.api ?: return
        go(Page.Screen(Screening(viewModelScope, api, of, values)))
    }
    /** The scenes with something a plugin named, or the scene itself. */
    fun open(t: Thing) { t.field?.let { if (it == "performers") person(t.id, t.name) else some(t.name, SceneQuery.with(it, t.id)) } ?: if (t.kind == "scene") go(Page.Scene(Full(t.id, t.name))) else Unit }
    /** One after another, so that what was cleared away isn't written again by something older. */
    private val writing = Dispatchers.IO.limitedParallelism(1)
    private fun later(work: () -> Unit) { viewModelScope.launch(writing) { work() } }

    private val asked = HashSet<String>()
    /** Gets covers before their cards are on the screen. Fetching and unpacking them takes a moment, which would show as empty cards. */
    fun ahead(l: Listing, places: IntRange) = ahead(places) { l[it] }
    fun ahead(places: IntRange, card: (Int) -> Card?) {
        for (i in places) card(i)?.cover?.let(::ahead)
        // By then the first ones have left the memory, and are asked for again if someone comes back.
        if (asked.size > 400) asked.clear()
    }
    private fun ahead(picture: String) { val api = (door as? Door.In)?.api ?: return; val app = getApplication<Application>(); if (asked.add(picture)) SingletonImageLoader.get(app).enqueue(ImageRequest.Builder(app).data(api.picture(picture, 480)).size(Size.ORIGINAL).build()) }

    fun go(p: Page) { pages += p }
    /** False if there is nothing to go back to. */
    fun back(): Boolean {
        if (pages.size > 1) { val left = pages.removeAt(pages.lastIndex); if (left is Page.Play) viewModelScope.launch { delay(100); told(); refresh() }; return true }
        if (tab != Tab.Home) { tab = Tab.Home; return true }
        return false
    }

    fun signOut() {
        val api = (door as? Door.In)?.api ?: return
        viewModelScope.launch {
            // Also when the server can't be reached: whoever hands this device on should be out of it.
            runCatching { api.signOut() }
            keep.token(null); forget(); open()
        }
    }
    fun otherServer() { keep.server(null); locked = false; forget(); door = Door.Address() }

    var theme by mutableStateOf(Theme.of(keep.theme)); private set
    var light by mutableStateOf(keep.light); private set
    fun wear(t: Theme = theme, l: Boolean = light) { theme = t; light = l; keep.theme = t.id; keep.light = l; Ink.wear(t, l) }

    val update = Update(app as AlcovaApp, keep, viewModelScope)

    // The lock. While it asks, every button goes here and none to the pages: see MainActivity.
    var locked by mutableStateOf(keep.lock != null); private set
    var asking by mutableStateOf<Asking?>(if (keep.lock != null) Asking.Open else null); private set
    var pressed by mutableStateOf(""); private set
    var note by mutableStateOf<String?>(null); private set
    private var checking = false

    /** What is asked for is a pattern to draw. */
    val drawn get() = (asking as? Asking.New)?.pattern ?: keep.pattern
    private val word get() = if (drawn) "pattern" else "code"
    fun newCode(pattern: Boolean = false) { pressed = ""; note = null; asking = Asking.New(pattern = pattern) }
    fun unlock() { keep.lock = null; locked = false }
    /** A whole pattern at once. A finger that only brushed the screen isn't a wrong one. */
    fun drew(dots: String) { if (checking) return; note = null; if (dots.length < Lock.SHORTEST) note = "Join at least ${Lock.SHORTEST} dots" else { pressed = dots; codeDone() } }
    /** Out of sight, so the next one to come may be someone else. */
    fun away() { pressed = ""; note = null; asking = if (locked) Asking.Open else null }
    /** Leaves the lock as it was. */
    fun keepCode() { if (asking is Asking.New) { pressed = ""; note = null; asking = null } }
    /** False if there was nothing to take back and the app may close. */
    fun backInCode(): Boolean {
        if (pressed.isNotEmpty()) { pressed = pressed.dropLast(1); return true }
        if (asking is Asking.New) { asking = null; return true }
        return false
    }
    fun press(c: Char) { note = null; if (pressed.length < Lock.LONGEST && !checking) pressed += c }
    fun codeDone() {
        val code = pressed; val a = asking
        if (checking || a == null) return
        when {
            a is Asking.New && code.length < Lock.SHORTEST -> note = "Press at least ${Lock.SHORTEST} buttons before OK"
            a is Asking.New && a.first == null -> { pressed = ""; asking = Asking.New(code, a.pattern) }
            a is Asking.New && a.first != code -> { pressed = ""; note = "Those weren't the same. Choose the $word again"; asking = Asking.New(pattern = a.pattern) }
            code.isEmpty() -> {}
            else -> {
                val wait = keep.waitUntil - System.currentTimeMillis()
                // More than the longest pause means that the clock was changed.
                if (a is Asking.Open && wait in 1..Lock.pause(99)) { pressed = ""; note = "Too many wrong ${word}s. Try again in ${wait / 1000 + 1} seconds"; return }
                checking = true
                viewModelScope.launch {
                    if (a is Asking.New) { keep.lock = withContext(Dispatchers.Default) { Lock.make(code) }; keep.pattern = a.pattern; locked = true; asking = null }
                    else if (withContext(Dispatchers.Default) { Lock.fits(code, keep.lock!!) }) { keep.wrong = 0; asking = null }
                    else { keep.wrong++; keep.waitUntil = System.currentTimeMillis() + Lock.pause(keep.wrong); note = "That isn't the $word" }
                    pressed = ""; checking = false
                }
            }
        }
    }

    // Last, as it uses all of the above.
    init { Ink.wear(theme, light); if (keep.entered) enter(api(keep.server!!, keep.token)); open() }
}
