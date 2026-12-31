package io.github.mrx31415.alcova.shared

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.ChoicesFrom
import io.github.mrx31415.alcova.core.ChooseFrom
import io.github.mrx31415.alcova.core.Ladder
import io.github.mrx31415.alcova.core.NewPick
import io.github.mrx31415.alcova.core.NotNow
import io.github.mrx31415.alcova.core.Pair2
import io.github.mrx31415.alcova.core.PairsNext
import io.github.mrx31415.alcova.core.PickKept
import io.github.mrx31415.alcova.core.Problem
import io.github.mrx31415.alcova.core.Run
import io.github.mrx31415.alcova.core.Says
import io.github.mrx31415.alcova.core.ShowPairs
import io.github.mrx31415.alcova.core.Two
import io.github.mrx31415.alcova.core.World
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.core.tells
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Choosing between two, one pair after another. The next one is mostly there at once: what was said is sent behind it. */
class Matching(private val scope: CoroutineScope, private val api: Api, /** performer, studio or tag */ val kind: String) {
    var pair by mutableStateOf<Pair2?>(null); private set
    var ladder by mutableStateOf<Ladder?>(null); private set
    var picked by mutableIntStateOf(0); private set
    /** Lights up for a moment, so that it is clear what was pressed. */
    var chosen by mutableStateOf<Says?>(null); private set
    var loading by mutableStateOf(true); private set
    var problem by mutableStateOf<String?>(null); private set
    /** What the last pick did. */
    var told by mutableStateOf<String?>(null); private set
    /** Said, but not with the server yet. */
    var waiting by mutableIntStateOf(0); private set
    var undoable by mutableStateOf(false); private set
    var fresh by mutableStateOf(false); private set

    private class Said(val pair: Pair2, val says: Says, /** What it was asked in, for Undo */ val run: Run, val metBefore: Boolean) { val request = UUID.randomUUID().toString(); var id: Long? = null }
    private var world: World? = null
    private var run = Run()
    private val ready = LinkedHashMap<Pair<Long, Long>, Pair2>()
    private val jobs = ArrayDeque<Said>(); private val done = ArrayDeque<Said>()
    private var going: Job? = null; private var sending: Job? = null; private var undoing = false

    init { gather() }

    /** Also after something went wrong. */
    fun again() { problem = null; if (world == null) gather() else { go(run, run.ask(world!!)); send() } }
    /** Those with the fewest picks first, or a mix. */
    fun freshly(on: Boolean) { val w = world ?: return; fresh = on; run = Run(fresh = on); go(run, run.ask(w)) }

    private fun gather() { going?.cancel(); loading = true; going = scope.launch {
        try {
            coroutineScope {
                val from = async { api.post<ChooseFrom, ChoicesFrom>("/me/pairs/from", ChooseFrom(kind)) }
                val made = async { api.get<PairsNext>("/me/pairs?kind=$kind&limit=20") }
                val l = async { api.get<Ladder>("/me/ladder?kind=$kind") }
                fun keys(x: List<List<Long>>) = x.mapTo(HashSet()) { Two(it[0], it[1]).key }
                val m = made.await(); val f = from.await(); ladder = l.await(); picked = m.picked
                for (p in m.pairs) ready[p.two.key] = p
                world = World(f.all, ladder!!.rungs, keys(f.met), keys(f.later), m.pairs.map { it.two })
            }
            show(run, run.ask(world!!))
        } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e); loading = false }
    } }

    private fun go(r: Run, t: Two?) { going?.cancel(); going = scope.launch { try { show(r, t) } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e); loading = false } } }
    /** Has what is needed to show these, all in one question. */
    private suspend fun fetch(l: List<Two?>) {
        val need = l.filterNotNull().filter { it.key !in ready }.distinctBy { it.key }
        if (need.isEmpty()) return
        val got: List<Pair2> = api.post("/me/pairs/show", ShowPairs(kind, need.map { listOf(it.left, it.right) }))
        while (ready.size > 60) ready.remove(ready.keys.first())
        for (p in got) ready[p.two.key] = p
    }
    /** Asks about these two, and makes ready what can come after. */
    private suspend fun show(r: Run, two: Two?) {
        var t = two; var now = r; run = now
        // One that is gone meanwhile can't be shown. Then it is as if it was left out.
        for (i in 0 until 20) {
            val x = t ?: break
            if (x.key !in ready) { loading = true; fetch(listOf(x)) }
            if (x.key in ready) break
            world = world!!.knows(x, Says.Later); now = now.after(x, Says.Later); t = now.ask(world!!)
        }
        run = now; pair = t?.let { x -> ready[x.key]?.facing(x) }; loading = false; problem = null
        // If this fails, it is asked for once more when it is needed.
        val x = t ?: return; val w = world!!
        try { fetch(listOf(Says.Left, Says.Later).map { s -> run.after(x, s).ask(w.knows(x, s)) }) } catch (e: CancellationException) { throw e } catch (_: Exception) {}
    }

    fun give(says: Says) {
        val p = pair ?: return; val w = world ?: return
        if (chosen != null || undoing) return
        val s = Said(p, says, run, p.two.key in w.met)
        world = w.knows(p.two, says); val next = run.after(p.two, says); if (says != Says.Later) picked++
        jobs += s; waiting = jobs.size; undoable = false; told = null; send()
        if (says == Says.Later) go(next, next.ask(world!!))
        else { chosen = says; scope.launch { delay(240); chosen = null; go(next, next.ask(world!!)) } }
    }

    private fun send() {
        if (sending?.isActive == true) return
        sending = scope.launch {
            var missed = 0
            while (true) {
                val s = jobs.firstOrNull() ?: break; val t = s.pair.two
                try {
                    if (s.says == Says.Later) api.nothing("/me/pairs/skip", NotNow(kind, t.left, t.right))
                    else s.id = api.post<NewPick, PickKept>("/me/picks", NewPick(s.request, kind, t.left, t.right, s.says.word, s.pair.scene?.id)).id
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
        val l: Ladder = api.get("/me/ladder?kind=$kind"); val was = ladder; ladder = l; world = world?.copy(ladder = l.rungs)
        if (s != null && was != null) told = if (was.rated == 0 && l.follows && l.rated > 0) "Ratings follow your picks now. In a browser, “Ratings…” on the ladder can turn that off" else tells(was, l, s.pair.two, s.says)
    } catch (e: CancellationException) { throw e } catch (_: Exception) {} }

    /** Takes back the last one and asks it again. */
    fun undo() {
        val s = done.lastOrNull() ?: return; val w = world ?: return
        if (jobs.isNotEmpty() || undoing || chosen != null) return
        undoing = true
        scope.launch {
            try {
                val t = s.pair.two; val id = s.id
                if (id == null) api.nothing("/me/pairs/skip", NotNow(kind, t.left, t.right, back = true)) else { api.delete("/me/picks/$id"); picked-- }
                done.removeLast(); told = null; world = w.copy(met = if (s.metBefore) w.met else w.met - t.key, later = w.later - t.key); ready[t.key] = s.pair; fresh = s.run.fresh
                if (id != null) climb(null)
                go(s.run, t)
            } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } finally { undoing = false; undoable = done.isNotEmpty() }
        }
    }
}
