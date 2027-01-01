package io.github.mrx31415.alcova.core

import kotlin.math.roundToLong
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonClassDiscriminator
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.encodeToJsonElement

// Pages of plugins where someone chooses. The server works out what shows and what a press does, an app only draws it and
// says what was pressed: see docs/v1/plugin-screens.md.

/** A page in the menu, and what it offers to do elsewhere. */
@Serializable data class MyScreen(val plugin: String, val id: String, val name: String, /** read, explore, review or compare. Null on an older server */ val shape: String? = null, val icon: String? = null, val offers: List<Offer> = emptyList()) {
    /** Pages to answer about pictures, and what goes with them, are for a browser. */
    val fits get() = shape != "review" && shape != "read"
}
/** Opens the page with `set` as a list of one time. The places are player and moment, and more on a newer server. */
@Serializable data class Offer(val name: String, val places: List<String> = emptyList(), val set: String)
/** A time in a scene, or a stretch of it. */
@Serializable data class SceneTime(val scene: Long, val at: Double, val to: Double? = null) {
    companion object {
        /** The server needs no more than thousandths. */
        fun of(scene: Long, from: Double, to: Double? = null) = SceneTime(scene, round(from), to?.takeIf { it > from }?.let(::round))
        private fun round(v: Double): Double = (v.coerceAtLeast(0.0) * 1000).roundToLong() / 1000.0
    }
}

@Serializable data class Pressed(val block: String, val action: Int? = null, val thing: SceneTime)
@Serializable data class GoOn(val block: String, val offset: Int)
/** What was chosen so far goes along each time, as the server keeps none of it. */
@Serializable data class AskScreen(val values: JsonObject, val press: Pressed? = null, val more: GoOn? = null, val draws: List<String> = ScreenBlock.DRAWS)
@Serializable data class ShownScreen(val name: String, val about: String = "", val by: String = "", val values: JsonObject = JsonObject(emptyMap()), val controls: List<ScreenBlock> = emptyList(), val main: List<ScreenBlock> = emptyList()) {
    /** With what follows in one block of `main`. A scene that is there already isn't added again. */
    fun with(more: ShownScreen, block: String): ShownScreen {
        val new = more.main.firstOrNull { it.id == block } as? ScreenBlock.Many ?: return this
        return copy(main = main.map { if (it.id == block && it is ScreenBlock.Many) it.and(new) else it })
    }
}
@Serializable data class NamedFilter(val name: String, val filter: JsonObject)
/** A filter someone kept under a name, in a browser. */
@Serializable data class SavedFilter(val page: String, val name: String, val query: JsonObject = JsonObject(emptyMap())) {
    val named get() = (query["filter"] as? JsonObject)?.takeIf { page == "scenes" }?.let { NamedFilter(name, it) }
    /** All of it as a list of scenes takes it, with its words and order. Null if it is for something else, or newer than this app. */
    val scenes get() = if (page != "scenes") null else runCatching { json.decodeFromJsonElement<SceneQuery>(query).copy(offset = 0, limit = 60) }.getOrNull()
}
@Serializable data class ChosenTime(val scene: Long, val at: Double, val to: Double? = null, val title: String, val picture: String, /** Why it doesn't count yet */ val problem: String? = null) { val time get() = SceneTime(scene, at, to) }
@Serializable data class ScreenThing(val scene: Card, val at: Double? = null, val picture: String? = null)
@Serializable data class ScreenAction(val name: String)

@OptIn(ExperimentalSerializationApi::class)
@Serializable @JsonClassDiscriminator("block") sealed interface ScreenBlock {
    val id: String
    /** Scenes, or moments of them. */
    sealed interface Many : ScreenBlock { val things: List<ScreenThing>; val actions: List<ScreenAction>; val next: Int?; val problem: String?
        fun and(more: Many): Many { val had = things.mapTo(HashSet()) { it.scene.id }; val all = things + more.things.filter { it.scene.id !in had }
            return when (this) { is Moments -> copy(things = all, next = more.next, problem = more.problem); is Scenes -> copy(things = all, next = more.next, problem = more.problem) } }
    }
    @Serializable @SerialName("text") data class Text(override val id: String, val text: String) : ScreenBlock
    @Serializable @SerialName("chosen") data class Chosen(override val id: String, val title: String, val times: List<ChosenTime> = emptyList()) : ScreenBlock
    @Serializable @SerialName("filter") data class Filter(override val id: String, val title: String, val value: String, val now: NamedFilter? = null) : ScreenBlock
    @Serializable @SerialName("choice") data class Choice(override val id: String, val title: String, val value: String, val of: List<String>, val now: String) : ScreenBlock
    @Serializable @SerialName("moments") data class Moments(override val id: String, override val things: List<ScreenThing> = emptyList(), override val actions: List<ScreenAction> = emptyList(), override val next: Int? = null, override val problem: String? = null) : Many
    @Serializable @SerialName("scenes") data class Scenes(override val id: String, override val things: List<ScreenThing> = emptyList(), override val actions: List<ScreenAction> = emptyList(), override val next: Int? = null, override val problem: String? = null) : Many
    @Serializable @SerialName("compare") data class Compare(override val id: String, /** performer, studio or tag */ val kind: String) : ScreenBlock
    @Serializable data class Unknown(override val id: String = "") : ScreenBlock
    companion object {
        /** What the apps draw. The server makes something simpler of the rest, or leaves it out. */
        val DRAWS = listOf("text", "chosen", "filter", "choice", "moments", "scenes", "compare")
    }
}

/** What was chosen, with this in it. Null takes it out. */
fun JsonObject.with(name: String, value: JsonElement?) = JsonObject(if (value == null || value is JsonNull) this - name else this + (name to value))
/** What a page starts with when it is opened from somewhere. */
fun Offer.opens(t: SceneTime) = JsonObject(mapOf(set to buildJsonArray { add(json.encodeToJsonElement(t)) }))
fun NamedFilter.value(): JsonElement = json.encodeToJsonElement(this)
