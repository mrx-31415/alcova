package io.github.mrx31415.alcova.shared

import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.People
import io.github.mrx31415.alcova.core.PeopleQuery
import io.github.mrx31415.alcova.core.PersonCard
import io.github.mrx31415.alcova.core.say
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/** A list of performers that grows as someone scrolls. */
class Crowd(private val api: Api, private val scope: CoroutineScope, val query: PeopleQuery) {
    val all = mutableStateListOf<PersonCard>()
    var total by mutableStateOf<Int?>(null); private set
    var problem by mutableStateOf<String?>(null); private set
    private var busy = false
    fun more() {
        if (busy || total?.let { all.size >= it } == true) return
        busy = true
        scope.launch {
            // Someone added meanwhile moves the others along, and one that comes twice would break the list.
            try { val r: People = api.post("/performers/query", query.copy(offset = all.size)); val have = all.mapTo(HashSet()) { it.id }; val new = r.items.filter { it.id !in have }; all += new; total = if (new.isEmpty()) all.size else r.total; problem = null }
            catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } finally { busy = false }
        }
    }
}
