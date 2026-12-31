package io.github.mrx31415.alcova.tv

import android.app.Application
import android.os.Build
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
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
import io.github.mrx31415.alcova.core.Keep
import io.github.mrx31415.alcova.core.Listing
import io.github.mrx31415.alcova.core.SceneQuery
import io.github.mrx31415.alcova.core.Status
import io.github.mrx31415.alcova.core.say
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import okhttp3.HttpUrl
import okhttp3.OkHttpClient

class AlcovaTv : Application(), SingletonImageLoader.Factory {
    /** The connection in use. Pictures go through it too, as they need the token. */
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

enum class Tab(val label: String) { Home("Home"), Scenes("Scenes"), Search("Search"), Settings("Settings") }

/** A page. It remembers what had the focus, so Back returns to it. */
sealed class Page {
    var focus: String? = null
    /** Something on it has the focus. */
    var held = false
    class Main : Page()
    class Scene(val id: Long, val title: String) : Page()
    class Play(val id: Long, val at: Double) : Page()
}

class Alcova(app: Application) : AndroidViewModel(app) {
    private val keep = Keep(app)
    var door by mutableStateOf<Door>(Door.Opening); private set
    val pages = mutableStateListOf<Page>(Page.Main())
    var tab by mutableStateOf(Tab.Home)

    /** Null until they came once. */
    var unfinished by mutableStateOf<List<Card>?>(null); private set
    var newest by mutableStateOf<Listing?>(null); private set
    var scenes by mutableStateOf<Listing?>(null); private set
    var found by mutableStateOf<Listing?>(null); private set
    var problem by mutableStateOf<String?>(null); private set
    var person by mutableStateOf<String?>(null); private set
    var typed by mutableStateOf("")
    private var opening: Job? = null

    init { open() }

    /** What this device is called in the list of signed-in devices. */
    val device: String get() = (Settings.Global.getString(getApplication<Application>().contentResolver, Settings.Global.DEVICE_NAME)?.trim()?.ifEmpty { null } ?: "${Build.MANUFACTURER} ${Build.MODEL}").filterNot(Char::isISOControl).take(60)

    fun connect(typed: String) {
        val u = Api.address(typed) ?: run { door = Door.Address("That isn't an address", typed); return }
        open(u)
    }
    fun open(to: HttpUrl? = keep.server) {
        if (to == null) { door = Door.Address(); return }
        val new = to != keep.server
        door = Door.Opening
        opening?.cancel()
        opening = viewModelScope.launch {
            try {
                val api = api(to, if (new) null else keep.token)
                val s: Status = api.get("/status")
                if (new) keep.server(to)
                when {
                    s.needsSetup -> door = Door.Trouble("This server isn't set up yet. Do that in a browser first")
                    s.signedIn -> enter(api)
                    else -> { keep.token(null); door = Door.SignIn(api(to, null)) }
                }
            } catch (e: CancellationException) { throw e } catch (e: Exception) {
                val why = if (e is java.io.IOException) say(e) else "There is no Alcova at that address"
                door = if (new) Door.Address(why, Api.origin(to).removePrefix("http://")) else Door.Trouble(why)
            }
        }
    }
    private fun api(u: HttpUrl, token: String?): Api = Api(u, token, stranger = { viewModelScope.launch { if ((door as? Door.In)?.api?.token == token) { keep.token(null); forget(); door = Door.SignIn(api(u, null)) } } })
        .also { getApplication<AlcovaTv>().http = it.http }

    fun signedIn(from: Api, token: String) { keep.token(token); enter(api(from.base, token)) }
    private fun enter(api: Api) {
        forget()
        door = Door.In(api)
        newest = Listing(viewModelScope, SceneQuery(sort = "created_at", limit = 30)) { api.post("/scenes/query", it) }
        sorted("date", true)
        refresh()
        viewModelScope.launch { runCatching { person = api.get<io.github.mrx31415.alcova.core.Me>("/me").name } }
    }
    private fun forget() { pages.clear(); pages += Page.Main(); tab = Tab.Home; unfinished = null; newest = null; scenes = null; found = null; person = null; typed = ""; problem = null }

    fun refresh() {
        val api = (door as? Door.In)?.api ?: return
        viewModelScope.launch {
            try { unfinished = api.get("/me/continue?limit=20"); problem = null } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) }
        }
        newest?.need(0)
        // While someone looks at Home, the first screens of Scenes get ready.
        viewModelScope.launch { delay(1200); scenes?.let { it.need(0); snapshotFlow { it[0] }.first { c -> c != null }; ahead(it, 0..15) } }
    }
    fun sorted(sort: String, desc: Boolean) {
        val api = (door as? Door.In)?.api ?: return
        scenes = Listing(viewModelScope, SceneQuery(sort = sort, desc = desc, seed = if (sort == "random") (1..1_000_000).random() else 0)) { api.post("/scenes/query", it) }
    }
    fun search() {
        val api = (door as? Door.In)?.api ?: return
        val q = typed.trim()
        if (q == found?.query?.q) return
        found = if (q.isEmpty()) null else Listing(viewModelScope, SceneQuery(q = q)) { api.post("/scenes/query", it) }.also { it.need(0) }
    }

    private val asked = HashSet<String>()
    /** Gets covers before their cards are on the screen. Fetching and unpacking them takes a moment, which would show as empty cards. */
    fun ahead(l: Listing, places: IntRange) {
        val api = (door as? Door.In)?.api ?: return
        val app = getApplication<Application>()
        for (i in places) l[i]?.cover?.let { if (asked.add(it)) SingletonImageLoader.get(app).enqueue(ImageRequest.Builder(app).data(api.picture(it, 480)).size(Size.ORIGINAL).build()) }
        // By then the first ones have left the memory, and are asked for again if someone comes back.
        if (asked.size > 400) asked.clear()
    }

    fun go(p: Page) { pages += p }
    /** False if there is nothing to go back to. */
    fun back(): Boolean {
        if (pages.size > 1) { val left = pages.removeAt(pages.lastIndex); if (left is Page.Play) refresh(); return true }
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
    fun otherServer() { keep.server(null); forget(); door = Door.Address() }
}
