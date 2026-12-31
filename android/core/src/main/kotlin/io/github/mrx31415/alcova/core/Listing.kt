package io.github.mrx31415.alcova.core

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** A long list, of which only what comes near the screen is loaded. It stays while its page is left, so Back shows it at once. */
class Listing(private val scope: CoroutineScope, val query: SceneQuery, /** How it began last time: shown until the server answers */ before: Page? = null, private val began: (Page) -> Unit = {}, private val load: suspend (SceneQuery) -> Page) {
    var total by mutableStateOf<Int?>(null); private set
    var problem by mutableStateOf<String?>(null); private set
    private val cards = mutableStateMapOf<Int, Card>()
    private val asked = mutableSetOf<Int>()

    init { if (before != null) { before.items.forEachIndexed { k, c -> cards[k] = c }; total = before.total } }

    /** The card there, or nothing while it is on its way. */
    operator fun get(i: Int): Card? { return cards[i] }
    private var near = 0
    /** Asks once more for the beginning and for what was looked at last. The rest follows when it comes near the screen. What is there stays meanwhile. */
    fun again() { asked.clear(); need(near); need(0) }
    /** Loads what is around this place, if it isn't here. */
    fun need(i: Int) {
        near = i
        val size = query.limit
        for (p in listOf(i / size, (i + size / 2) / size)) if ((total?.let { p * size < it } ?: (p == 0)) && asked.add(p)) scope.launch {
            try {
                val r = load(query.copy(offset = p * size))
                r.items.forEachIndexed { k, c -> cards[p * size + k] = c }
                total = r.total; problem = null; if (p == 0) began(r)
            } catch (e: CancellationException) { throw e } catch (e: Exception) { asked.remove(p); problem = say(e) }
        }
    }
}

/** An error in words for people. */
fun say(e: Throwable): String = if (e is Problem) e.message!! else "The server can't be reached"
