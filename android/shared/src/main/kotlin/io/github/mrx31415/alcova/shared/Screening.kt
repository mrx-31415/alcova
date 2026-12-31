package io.github.mrx31415.alcova.shared

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.AskScreen
import io.github.mrx31415.alcova.core.GoOn
import io.github.mrx31415.alcova.core.MyScreen
import io.github.mrx31415.alcova.core.NamedFilter
import io.github.mrx31415.alcova.core.Pressed
import io.github.mrx31415.alcova.core.Problem
import io.github.mrx31415.alcova.core.SavedFilter
import io.github.mrx31415.alcova.core.SceneTime
import io.github.mrx31415.alcova.core.ScreenBlock
import io.github.mrx31415.alcova.core.ShownScreen
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.core.with
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject

/** A plugin's page where someone chooses, as it is now. It lives as long as the page can be come back to. */
class Screening(private val scope: CoroutineScope, private val api: Api, val of: MyScreen, private var values: JsonObject) {
    var shown by mutableStateOf<ShownScreen?>(null); private set
    var problem by mutableStateOf<String?>(null); private set
    var busy by mutableStateOf(false); private set
    /** Goes up with each change someone made, once its answer is there. */
    var turn by mutableIntStateOf(0); private set
    /** Filters they kept, to choose scenes with. */
    var saved by mutableStateOf<List<NamedFilter>>(emptyList()); private set
    private val path = "/screens/${of.plugin}/${of.id}/query"
    private var asking: Job? = null
    private var going: Job? = null

    private var matching: Matching? = null
    /** Two to choose between, if the page is for that. It goes on where it was. */
    fun matching(kind: String) = matching?.takeIf { it.kind == kind } ?: Matching(scope, api, kind).also { matching = it }

    init { again() }

    fun again() {
        ask(AskScreen(values), false)
        scope.launch { try { saved = api.get<List<SavedFilter>>("/me/filters").mapNotNull { it.named } } catch (e: CancellationException) { throw e } catch (_: Exception) {} }
    }
    fun set(name: String, value: JsonElement?) = ask(AskScreen(values.with(name, value)), true)
    fun press(block: String, thing: SceneTime, action: Int? = null) = ask(AskScreen(values, press = Pressed(block, action, thing)), true)
    /** What there was stays until the answer is here. */
    private fun ask(what: AskScreen, changes: Boolean) {
        // Someone's own change isn't dropped for one that only looks again.
        if (!changes && busy) return
        asking?.cancel(); going?.cancel(); busy = true
        asking = scope.launch {
            try { val s: ShownScreen = api.post(path, what); shown = s; values = s.values; problem = null; if (changes) turn++ }
            catch (e: CancellationException) { throw e }
            catch (e: Exception) { problem = if (e is Problem && e.status == 404) "This page isn't there. Its plugin may be off" else say(e) }
            busy = false
        }
    }
    /** What follows in a list, when its end comes near. */
    fun more(b: ScreenBlock.Many) {
        val from = b.next ?: return
        if (busy || going?.isActive == true) return
        going = scope.launch {
            try { val s: ShownScreen = api.post(path, AskScreen(values, more = GoOn(b.id, from))); shown = shown?.with(s, b.id) }
            catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) }
        }
    }
}
