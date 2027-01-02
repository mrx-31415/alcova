package io.github.mrx31415.alcova.shared

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.NewSpark
import io.github.mrx31415.alcova.core.Problem
import io.github.mrx31415.alcova.core.SparkKept
import io.github.mrx31415.alcova.core.SparkPlace
import io.github.mrx31415.alcova.core.SparkPlaces
import io.github.mrx31415.alcova.core.Whose
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.core.together
import java.io.IOException
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** Outlives the page: a spark given just before leaving still arrives. */
private val sending = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

/** Someone's sparks in one scene or for one performer: where they are, and giving and taking back. It shows at once, and is told if it couldn't be saved. */
class Sparks(private val api: Api, private val scene: Long?, private val performer: Long?) {
    private class One(val seconds: Double?) { val id = CompletableDeferred<Long?>() }
    /** False on a server from before there were sparks. */
    var can by mutableStateOf(false); private set
    var places by mutableStateOf<List<SparkPlace>>(emptyList()); private set
    /** How many more there are than the page was told. */
    var more by mutableIntStateOf(0); private set
    /** Goes up with each one given, for what is drawn then. */
    var given by mutableIntStateOf(0); private set
    /** Who they were for can still be said, or the last one taken back. */
    private var last by mutableStateOf<List<One>>(emptyList())
    val asks get() = last.isNotEmpty()
    var chosen by mutableStateOf<Long?>(null); private set
    var problem by mutableStateOf<String?>(null); private set
    /** One after another, so that what is pressed last is what stays. */
    private val line = Mutex()

    suspend fun read() { try { places = api.get<SparkPlaces>("/me/sparks/places?" + (if (scene != null) "scene=$scene&limit=500" else "performer=$performer&limit=30")).items; can = true } catch (e: CancellationException) { throw e } catch (e: Exception) { if (e is Problem && e.status == 404) can = false } }
    fun give(at: Double?) {
        val one = One(if (scene != null && at != null && at > 0) Math.round(at * 10) / 10.0 else null); val name = UUID.randomUUID().toString()
        last = if (asks && chosen == null && together(last.last().seconds, one.seconds)) last + one else listOf(one)
        chosen = null; problem = null; more++; given++
        sending.launch {
            var tries = 0
            while (true) try { one.id.complete(api.post<NewSpark, SparkKept>("/me/sparks", NewSpark(name, scene, performer, one.seconds)).id); break }
            catch (e: Exception) { if (e is Problem || e !is IOException || tries == 3) { one.id.complete(null); more--; last = last - one; problem = "Your spark wasn’t saved. " + say(e); return@launch }; delay(1000L shl tries++) }
            read()
        }
    }
    fun undo() {
        val one = last.lastOrNull() ?: return; last = last - one; more--
        sending.launch { line.withLock { // It never arrived, and was taken off the number for that already.
            val id = one.id.await(); if (id == null) { more++; return@launch }
            try { api.delete("/me/sparks/$id") } catch (e: Exception) { more++; problem = "Your spark wasn’t taken back. " + say(e) } }; read() }
    }
    /** For one of the cast. The same one again makes it for everyone. */
    fun whose(who: Long) {
        val of = last; val was = chosen; val now = who.takeIf { it != was }; if (of.isEmpty()) return; chosen = now
        sending.launch { line.withLock { val ids = of.mapNotNull { it.id.await() }; if (ids.isNotEmpty()) try { api.change("/me/sparks/whose", Whose(ids, now)) } catch (e: Exception) { if (last === of) chosen = was; problem = "Who it was for wasn’t saved. " + say(e) } }; read() }
    }
    fun settled() { last = emptyList(); chosen = null; problem = null }
}
@Composable fun rememberSparks(api: Api, scene: Long? = null, performer: Long? = null): Sparks {
    val s = remember(scene, performer) { Sparks(api, scene, performer) }
    LaunchedEffect(s) { s.read() }
    return s
}
