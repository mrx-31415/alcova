package io.github.mrx31415.alcova.core

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** A long list, of which only what comes near the screen is loaded. It stays while its page is left, so Back shows it at once. */
open class Paged<T : Any>(private val scope: CoroutineScope, private val size: Int, before: Pair<List<T>, Int>? = null, /** From here on, and how many there are in all */ private val load: suspend (Int) -> Pair<List<T>, Int>) {
    var total by mutableStateOf<Int?>(null); private set
    var problem by mutableStateOf<String?>(null); private set
    private val there = mutableStateMapOf<Int, T>()
    private val asked = mutableSetOf<Int>()

    init { if (before != null) { before.first.forEachIndexed { k, c -> there[k] = c }; total = before.second } }

    /** What is there, or nothing while it is on its way. */
    operator fun get(i: Int): T? { return there[i] }
    private var near = 0
    /** Asks once more for the beginning and for what was looked at last. The rest follows when it comes near the screen. What is there stays meanwhile. */
    fun again() { asked.clear(); need(near); need(0) }
    /** Loads what is around this place, if it isn't here. */
    fun need(i: Int) {
        near = i
        for (p in listOf(i / size, (i + size / 2) / size)) if ((total?.let { p * size < it } ?: (p == 0)) && asked.add(p)) scope.launch {
            try { val (l, n) = load(p * size); l.forEachIndexed { k, c -> there[p * size + k] = c }; total = n; problem = null }
            catch (e: CancellationException) { throw e } catch (e: Exception) { asked.remove(p); problem = say(e) }
        }
    }
}
class Listing(scope: CoroutineScope, val query: SceneQuery, /** How it began last time: shown until the server answers */ before: Page? = null, began: (Page) -> Unit = {}, load: suspend (SceneQuery) -> Page) :
    Paged<Card>(scope, query.limit, before?.let { it.items to it.total }, { from -> load(query.copy(offset = from)).also { if (from == 0) began(it) }.let { it.items to it.total } })

/** An error in words for people. */
fun say(e: Throwable): String = if (e is Problem) e.message!! else "The server can't be reached"
