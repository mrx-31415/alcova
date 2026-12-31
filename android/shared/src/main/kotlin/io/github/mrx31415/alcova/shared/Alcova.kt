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
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Card
import io.github.mrx31415.alcova.core.Hits
import io.github.mrx31415.alcova.core.Keep
import io.github.mrx31415.alcova.core.Listing
import io.github.mrx31415.alcova.core.Lock
import io.github.mrx31415.alcova.core.Maker
import io.github.mrx31415.alcova.core.Me
import io.github.mrx31415.alcova.core.MomentPage
import io.github.mrx31415.alcova.core.MomentQuery
import io.github.mrx31415.alcova.core.MyPage
import io.github.mrx31415.alcova.core.MyScreen
import io.github.mrx31415.alcova.core.Problem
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
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.add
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

enum class Tab(val label: String) { Home("Home"), Scenes("Scenes"), Search("Search"), Plugins("Plugins"), Settings("Settings") }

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
    class Some(val title: String, val list: Listing, /** All of them are with this performer */ val who: Long? = null) : Page()
    /** What a plugin saw in a scene, and asking it to look. */
    class Seen(val scene: Full) : Page()
    /** A page a plugin made. */
    class Made(val of: MyPage) : Page()
    /** A page of a plugin where someone chooses. */
    class Screen(val now: Screening) : Page()
    /** Where it is changes while it plays, so it goes on there after the lock. */
    class Play(val id: Long, var at: Double) : Page()
}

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
    val tabs get() = Tab.entries.filter { it != Tab.Plugins || me?.let { m -> m.pages.isNotEmpty() || m.screens.isNotEmpty() } == true }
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
    private fun api(u: HttpUrl, token: String?): Api = Api(u, token, stranger = { viewModelScope.launch { if ((door as? Door.In)?.api?.token == token) { keep.token(null); forget(); door = Door.SignIn(api(u, null)) } } })
        .also { getApplication<AlcovaApp>().http = it.http }

    fun signedIn(from: Api, token: String) { keep.token(token); enter(api(from.base, token)) }
    private fun enter(api: Api) {
        forget()
        door = Door.In(api); keep.entered = true
        if (!getApplication<AlcovaApp>().lists) return
        unfinished = keep.last("on"); rows = keep.last("rows") ?: emptyList()
        newest = Listing(viewModelScope, SceneQuery(sort = "created_at", limit = 30), keep.last("new"), { later { keep.remember("new", it) } }) { api.post("/scenes/query", it) }
        sorted("date", true)
        refresh()
        me = keep.last("me")
    }
    private fun forget() { pages.clear(); pages += Page.Main(); tab = Tab.Home; unfinished = null; newest = null; rows = emptyList(); scenes = null; found = null; me = null; typed = ""; problem = null }

    fun refresh() {
        val api = (door as? Door.In)?.api ?: return
        viewModelScope.launch {
            try { val on: List<Card> = api.get("/me/continue?limit=20"); unfinished = on; problem = null; later { keep.remember("on", on) } } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) }
        }
        newest?.again(); for (p in pages) { if (p is Page.Some) p.list.again(); if (p is Page.Screen) p.now.again() }
        update.look()
        // Asked again each time, as plugins come and go.
        viewModelScope.launch { try { val now: Me = api.get("/me"); me = now; if (tab !in tabs) tab = Tab.Home; later { keep.remember("me", now) } } catch (e: CancellationException) { throw e } catch (_: Exception) {} }
        viewModelScope.launch {
            // What was there stays if this fails. Continue watching says that there is no connection.
            try {
                val first = suggested(api, null, 0, ROW)
                // A list can be gone by the time it is asked for, and then only that one is left out.
                val all = if (first.lanes.isEmpty()) listOf(rowed(null, "For you", first)) else first.lanes.map { l -> async {
                    try { (if (l.id == first.lane) first else suggested(api, l.id, 0, ROW)).let { rowed(l.id, l.name, it) } }
                    catch (e: CancellationException) { throw e } catch (_: Problem) { null } catch (_: Exception) { rows.find { it.id == l.id } }
                } }.awaitAll().filterNotNull()
                val full = all.filter { it.scenes.isNotEmpty() }
                if (full != rows) { rows = full; later { keep.remember("rows", full) } }
            } catch (e: CancellationException) { throw e } catch (_: Exception) {}
        }
        // While someone looks at Home, the first screens of Scenes get ready.
        viewModelScope.launch { delay(400); scenes?.let { it.again(); snapshotFlow { it[0] }.first { c -> c != null }; ahead(it, 0..15) } }
    }
    fun sorted(sort: String, desc: Boolean) {
        val api = (door as? Door.In)?.api ?: return
        val usual = sort == "date"
        scenes = Listing(viewModelScope, SceneQuery(sort = sort, desc = desc, seed = if (sort == "random") (1..1_000_000).random() else 0), if (usual) keep.last("scenes") else null, { if (usual) later { keep.remember("scenes", it) } }) { api.post("/scenes/query", it) }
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

    private fun rowed(id: String?, name: String, s: Suggestions) = Rowed(id, name, s.total, s.page().items, s.items.mapNotNull { x -> x.reasons.say()?.let { x.scene.id to it } }.toMap())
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
    fun person(id: Long, name: String) {
        val api = (door as? Door.In)?.api ?: return
        go(Page.Some(name, Listing(viewModelScope, SceneQuery.with("performers", id)) { api.post("/scenes/query", it) }.also { it.need(0) }, id))
    }
    /** A plugin's page, with what was chosen for it already. */
    fun screen(of: MyScreen, values: JsonObject = JsonObject(emptyMap())) {
        val api = (door as? Door.In)?.api ?: return
        go(Page.Screen(Screening(viewModelScope, api, of, values)))
    }
    /** The scenes with something a plugin named, or the scene itself. */
    fun open(t: Thing) { t.field?.let { if (it == "performers") person(t.id, t.name) else some(t.name, SceneQuery.with(it, t.id)) } ?: if (t.kind == "scene") go(Page.Scene(Full(t.id, t.name))) else Unit }
    private fun later(work: () -> Unit) { viewModelScope.launch(Dispatchers.IO) { work() } }

    private val asked = HashSet<String>()
    /** Gets covers before their cards are on the screen. Fetching and unpacking them takes a moment, which would show as empty cards. */
    fun ahead(l: Listing, places: IntRange) = ahead(places) { l[it] }
    fun ahead(places: IntRange, card: (Int) -> Card?) {
        val api = (door as? Door.In)?.api ?: return
        val app = getApplication<Application>()
        for (i in places) card(i)?.cover?.let { if (asked.add(it)) SingletonImageLoader.get(app).enqueue(ImageRequest.Builder(app).data(api.picture(it, 480)).size(Size.ORIGINAL).build()) }
        // By then the first ones have left the memory, and are asked for again if someone comes back.
        if (asked.size > 400) asked.clear()
    }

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
