package io.github.mrx31415.alcova.shared

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.mrx31415.alcova.core.Among
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.AskScreen
import io.github.mrx31415.alcova.core.ChoicesFrom
import io.github.mrx31415.alcova.core.ChooseFrom
import io.github.mrx31415.alcova.core.Keep
import io.github.mrx31415.alcova.core.Ladder
import io.github.mrx31415.alcova.core.Met
import io.github.mrx31415.alcova.core.Mode
import io.github.mrx31415.alcova.core.Moved
import io.github.mrx31415.alcova.core.MyScreen
import io.github.mrx31415.alcova.core.NewPick
import io.github.mrx31415.alcova.core.NotNow
import io.github.mrx31415.alcova.core.Pair2
import io.github.mrx31415.alcova.core.PairsNext
import io.github.mrx31415.alcova.core.PickKept
import io.github.mrx31415.alcova.core.Problem
import io.github.mrx31415.alcova.core.Round as Minute
import io.github.mrx31415.alcova.core.Run
import io.github.mrx31415.alcova.core.Says
import io.github.mrx31415.alcova.core.ScreenBlock
import io.github.mrx31415.alcova.core.Show
import io.github.mrx31415.alcova.core.ShowPairs
import io.github.mrx31415.alcova.core.ShownScreen
import io.github.mrx31415.alcova.core.Sort
import io.github.mrx31415.alcova.core.Told
import io.github.mrx31415.alcova.core.Two
import io.github.mrx31415.alcova.core.World
import io.github.mrx31415.alcova.core.festive
import io.github.mrx31415.alcova.core.moves
import io.github.mrx31415.alcova.core.reached
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.core.tells
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A plugin's pages where two are compared, as one: what is compared, how the two are chosen, and the ladder. */
class Versus(private val scope: CoroutineScope, private val api: Api, private val keep: Keep, val name: String, private val screens: List<MyScreen>, one: String? = null) {
    enum class Place { Start, Play, Ladder }
    var place by mutableStateOf(Place.Start)
    /** Where Back from the ladder goes. */
    var before = Place.Start
    /** What can be compared, such as performer, with the name of its page. */
    var kinds by mutableStateOf(listOfNotNull(one?.let { it to name })); private set
    var now by mutableStateOf<Matching?>(null); private set
    var problem by mutableStateOf<String?>(null); private set
    private val all = HashMap<String, Matching>()
    init { if (one != null) turn(one) else look() }
    /** Which kind each page is for is written in it. */
    fun look() { problem = null; scope.launch {
        try {
            kinds = coroutineScope { screens.map { s -> async { api.post<AskScreen, ShownScreen>("/screens/${s.plugin}/${s.id}/query", AskScreen(kotlinx.serialization.json.JsonObject(emptyMap()))).main.firstNotNullOfOrNull { it as? ScreenBlock.Compare }?.let { it.kind to s.name } } }.awaitAll() }.filterNotNull()
            val last = keep.last<String>("versus"); (kinds.firstOrNull { it.first == last } ?: kinds.firstOrNull())?.let { turn(it.first) }
        } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) }
    } }
    fun turn(kind: String) { if (now?.kind == kind) return; now = all.getOrPut(kind) { Matching(scope, api, keep, kind) }; keep.remember("versus", kind) }
    fun play(r: Run) { now?.start(r); place = Place.Play }
    fun ladder() { before = place; place = Place.Ladder }
    /** False if there is nothing here to go back to. */
    fun back(): Boolean { if (place == Place.Start) return false; if (place == Place.Play) now?.stop(); place = if (place == Place.Ladder) before else Place.Start; return true }
    fun again() { now?.refresh() }
}

/** Something to celebrate, once. What it says is also there as text. */
class Cheer(val shout: String? = null, val confetti: Boolean = false)

/** Choosing between two, one pair after another. The next one is mostly there at once: what was said is sent behind it. */
class Matching(private val scope: CoroutineScope, private val api: Api, private val keep: Keep, /** performer, studio or tag */ val kind: String) {
    var pair by mutableStateOf<Pair2?>(null); private set
    var ladder by mutableStateOf<Ladder?>(null); private set
    var world by mutableStateOf<World?>(null); private set
    var run by mutableStateOf<Run>(Run.Open()); private set
    var picked by mutableIntStateOf(0); private set
    /** Lights up for a moment, so that it is clear what was pressed. */
    var chosen by mutableStateOf<Says?>(null); private set
    var loading by mutableStateOf(true); private set
    var problem by mutableStateOf<String?>(null); private set
    /** What the last pick did. */
    var told by mutableStateOf<Told?>(null); private set
    /** Said, but not with the server yet. */
    var waiting by mutableIntStateOf(0); private set
    var undoable by mutableStateOf(false); private set
    /** Out of whom they come. */
    var among by mutableStateOf(keep.last<Among>("among-$kind") ?: Among()); private set
    /** Picks in a row, until one is put off. */
    var streak by mutableIntStateOf(0); private set
    /** The row that was just ended by putting one off. */
    var ended by mutableIntStateOf(0); private set
    /** What the last pick did to the two, once the server told. */
    var moved by mutableStateOf<List<Moved>>(emptyList()); private set
    /** Picks made on this visit, and up to which of them the ladder is shown. */
    var given by mutableIntStateOf(0); private set
    var landed by mutableIntStateOf(0); private set
    /** How the whole ladder is looked at. */
    var show by mutableStateOf(Show.All); var sort by mutableStateOf(Sort.Place)
    private val records = HashMap<Long, List<Met>>()
    /** How someone did against each they met, or null if that can't be had now. */
    suspend fun record(id: Long): List<Met>? = records[id] ?: try { api.get<List<Met>>("/me/ladder/record?kind=$kind&id=$id").also { records[id] = it } } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
    var round by mutableStateOf<Minute?>(null); private set
    /** The best score of a quick round on this device. */
    var high by mutableIntStateOf(keep.last<Int>("quick-$kind") ?: 0); private set
    var cheer by mutableStateOf<Cheer?>(null); private set
    /** Who the slots stand for. */
    var slots by mutableStateOf<List<Long>>(emptyList()); private set

    private class Said(val pair: Pair2, val says: Says, /** What it was asked in, for Undo */ val run: Run, val met: Long?, val round: Minute?, val n: Int) { val request = UUID.randomUUID().toString(); var id: Long? = null }
    private val ready = LinkedHashMap<Pair<Long, Long>, Pair2>()
    private val jobs = ArrayDeque<Said>(); private val done = ArrayDeque<Said>()
    /** Who may come next, the likelier ones first. */
    var coming by mutableStateOf<List<Pair2>>(emptyList()); private set
    /** What comes after each answer to these two. */
    private var ahead: Pair<Two, Map<Says, Two?>>? = null
    private var going: Job? = null; private var sending: Job? = null; private var clock: Job? = null; private var undoing = false; private var gave = 0L; private var since = 0L

    init { gather() }

    /** Also after something went wrong. */
    fun again() { problem = null; val w = world; if (w == null) gather() else { go(run); send() } }
    /** The ladder may have changed elsewhere. */
    fun refresh() { if (world != null && jobs.isEmpty()) scope.launch { climb(null) } }
    fun from(a: Among) { among = a; keep.remember("among-$kind", a); stop(); gather() }
    fun start(r: Run) {
        val w = world; stop(); round = null; told = null; streak = 0; ended = 0; moved = emptyList(); if (w == null) { run = r; return }
        pair = null; loading = true
        go(r) { if (pair != null) { if (r.mode == Mode.Quick) { round = Minute(now() + Minute.LONG, high = high); cheer = Cheer("Go!"); clock = scope.launch { delay(Minute.LONG); finish() } } else if (r is Run.Cup) cheer = Cheer((run as Run.Cup).name) } }
    }
    /** The same way once more. */
    fun another() { val w = world ?: return; start(when (val r = run) { is Run.Crown -> Run.crown(w); is Run.Cup -> Run.cup(w, r.order.size, picked + 1L); is Run.Climb -> Run.Open(); is Run.Open -> Run.Open(r.mode) }) }
    /** A quick round doesn't go on while nobody looks. */
    fun stop() { clock?.cancel(); if (round?.done == false) { round = null; run = Run.Open() } }
    fun finish() {
        val r = round?.takeIf { !it.done } ?: return
        clock?.cancel(); going?.cancel(); val end = r.copy(done = true); round = end; pair = null; loading = false; chosen = null; run = Run.Open(Mode.Quick, over = true)
        if (end.record) { high = end.score; keep.remember("quick-$kind", high) }
        cheer = Cheer(confetti = true)
    }

    private fun gather() { going?.cancel(); loading = true; pair = null; going = scope.launch {
        try {
            coroutineScope {
                val from = async { api.post<ChooseFrom, ChoicesFrom>("/me/pairs/from", among.asks(kind)) }
                val made = async { api.get<PairsNext>("/me/pairs?kind=$kind&limit=20") }
                val l = async { api.get<Ladder>("/me/ladder?kind=$kind") }
                val m = made.await(); val f = from.await(); ladder = l.await(); if (jobs.isEmpty()) picked = m.picked
                for (p in m.pairs) ready[p.two.key] = p
                // What was said but isn't saved yet, the server doesn't know.
                world = jobs.fold(World(f.all, ladder!!.rungs, f.met.associate { Two(it[0], it[1]).key to it[2] }, f.later.mapTo(HashSet()) { Two(it[0], it[1]).key }, m.pairs.map { it.two })) { w, s -> w.knows(s.pair.two, s.says) }
                slots = world!!.slots()
            }
            if (run.mode != Mode.Mixed && run.mode != Mode.New) run = Run.Open()
            show(run, next(run))
        } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e); loading = false }
    } }

    /** With thousands to choose from this takes a while, which the screen mustn't wait for. */
    private suspend fun next(r: Run): Two? { val w = world!!; return withContext(Dispatchers.Default) { r.ask(w) } }
    private fun go(r: Run, t: suspend () -> Two? = { next(r) }, then: () -> Unit = {}) { going?.cancel(); going = scope.launch { try { show(r, t(), then) } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e); loading = false } } }
    /** Has what is needed to show these, all in one question. */
    private suspend fun fetch(l: List<Two?>) {
        val need = l.filterNotNull().filter { it.key !in ready }.distinctBy { it.key }
        if (need.isEmpty()) return
        val got: List<Pair2> = api.post("/me/pairs/show", ShowPairs(kind, need.map { listOf(it.left, it.right) }))
        while (ready.size > 60) ready.remove(ready.keys.first())
        for (p in got) ready[p.two.key] = p
    }
    /** Asks about these two, and makes ready what can come after. */
    private suspend fun show(r: Run, two: Two?, then: () -> Unit = {}) {
        var t = two; var now = r; run = now
        // One that is gone meanwhile can't be shown. Then it is as if it was left out.
        for (i in 0 until 20) {
            val x = t ?: break
            if (x.key !in ready) { loading = true; fetch(listOf(x)) }
            if (x.key in ready) break
            world = world!!.knows(x, Says.Later); now = now.after(world!!, x, Says.Later); t = next(now)
        }
        val ended = pair != null && t == null && now.over
        run = now; pair = t?.let { x -> ready[x.key]?.facing(x) }; loading = false; problem = null; since = now(); then()
        if (ended) cheer = Cheer(confetti = true)
        // If this fails, it is asked for once more when it is needed.
        val x = t ?: return; val w = world!!
        try { val l = withContext(Dispatchers.Default) { Says.entries.associateWith { s -> val k = w.knows(x, s); now.after(k, x, s).ask(k) } }; ahead = x to l; fetch(l.values.toList()); coming = l.values.mapNotNull { n -> n?.let { ready[it.key] } }.distinct() } catch (e: CancellationException) { throw e } catch (_: Exception) {}
    }
    private fun now() = System.nanoTime() / 1_000_000

    /** False if it wasn't taken: a second press right after a pick was meant for the pair before. */
    fun give(says: Says): Boolean {
        val p = pair ?: return false; val w = world ?: return false
        if (chosen != null || undoing || now() - gave < 350) return false
        gave = now(); val s = Said(p, says, run, w.met[p.two.key], round, if (says == Says.Later) given else ++given)
        val k = w.knows(p.two, says); world = k; val was = run; val next = was.after(k, p.two, says); if (says != Says.Later) picked++
        round = round?.scored(now() - since, says); if (says == Says.Later) { ended = streak; streak = 0 } else { streak++; ended = 0 }
        val r = round
        (when {
            was is Run.Cup && next is Run.Cup && next.round.size < was.round.size && next.round.size > 1 -> next.name
            was is Run.Crown && next is Run.Crown && next.id != was.id -> "New crown!"
            r != null && r.times > (s.round?.times ?: 1) -> "${r.name}! ×${r.times}"
            streak in listOf(10, 25, 50, 100, 200) -> "$streak in a row!"
            says != Says.Later && festive(picked) -> "%,d picks!".format(picked)
            else -> null
        })?.let { cheer = Cheer(it) }
        jobs += s; waiting = jobs.size; undoable = false; told = null; send()
        // What comes next was mostly found while this was asked, and is there already.
        val known = ahead?.takeIf { it.first == p.two }?.second; val two = suspend { if (known != null) known[says] else next(next) }
        if (says == Says.Later) go(next, two)
        else { chosen = says; going?.cancel(); going = scope.launch { delay(320); chosen = null; if (round?.done != true) go(next, two) } }
        return true
    }

    private fun send() {
        if (sending?.isActive == true) return
        sending = scope.launch {
            var missed = 0
            while (true) {
                val s = jobs.firstOrNull() ?: break; val t = s.pair.two
                try {
                    if (s.says == Says.Later) api.nothing("/me/pairs/skip", NotNow(kind, t.left, t.right))
                    else s.id = api.post<NewPick, PickKept>("/me/picks", NewPick(s.request, kind, t.left, t.right, s.says.word, s.pair.scene?.id, (s.run as? Run.Cup)?.takeIf { it.round.size == 2 }?.order?.size)).id
                    done += s; if (done.size > 20) done.removeFirst()
                } catch (e: CancellationException) { throw e } catch (e: Exception) {
                    // It stays here until the server has it. One that is refused for good isn't sent again.
                    if (e !is Problem || e.status >= 500 || e.status == 429) { if (++missed > 1) problem = say(e); delay(minOf(30_000L, 1000L shl minOf(missed, 5))); continue }
                    if (s.says != Says.Later) picked--; problem = say(e)
                }
                if (missed > 0) { missed = 0; problem = null }
                jobs.removeFirst(); waiting = jobs.size
                if (s.id != null) climb(s)
            }
            undoable = done.isNotEmpty()
        }
    }
    /** The ladder as it is after a pick. If it can't be had now, it comes along with the next one. */
    private suspend fun climb(s: Said?) { try {
        val l: Ladder = api.get("/me/ladder?kind=$kind"); val was = ladder; records.clear(); ladder = l; moved = if (s != null && was != null) moves(was, l, s.pair.two) else emptyList(); if (s != null) landed = s.n; world = world?.copy(ladder = l.rungs)
        if (s != null && was != null) { told = if (was.rated == 0 && l.follows && l.rated > 0) Told("Ratings follow your picks now. In a browser, “Ratings…” on the ladder can turn that off") else tells(was, l, s.pair.two, s.says).let { t -> if (t?.big == true) t else reached(was, l, slots) ?: t }; if (told?.big == true) cheer = Cheer(confetti = true) }
    } catch (e: CancellationException) { throw e } catch (_: Exception) {} }

    /** Takes back the last one and asks it again. */
    fun undo() {
        val s = done.lastOrNull() ?: return; val w = world ?: return
        if (jobs.isNotEmpty() || undoing || chosen != null) return
        undoing = true
        scope.launch {
            try {
                val t = s.pair.two; val id = s.id
                if (id == null) api.nothing("/me/pairs/skip", NotNow(kind, t.left, t.right, back = true)) else { api.delete("/me/picks/$id"); picked--; streak = maxOf(0, streak - 1) }
                done.removeLast(); told = null; world = w.copy(met = if (s.met != null) w.met + (t.key to s.met) else w.met - t.key, later = w.later - t.key); ready[t.key] = s.pair
                if (id != null) climb(null)
                // The clock of a quick round goes on. After it, there is no going back into it.
                val on = round?.takeIf { !it.done }; if (on != null && s.round != null) round = s.round.copy(ends = on.ends)
                if (on == null) round = null
                go(if (s.run.mode == Mode.Quick && on == null) Run.Open() else s.run, { t })
            } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } finally { undoing = false; undoable = done.isNotEmpty() }
        }
    }
}
