package io.github.mrx31415.alcova.core

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonClassDiscriminator
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.roundToInt

// Pages of plugins. A plugin only gives data, in blocks of a few kinds. Each app draws those its own way: see docs/v1/plugin-pages.md.

/** A page in the menu. */
@Serializable data class MyPage(val plugin: String, val id: String, val name: String)
@Serializable data class ShownPage(val page: PluginPage, val by: String, val at: Long, val scenes: List<Card> = emptyList())
@Serializable data class PluginPage(val id: String, val name: String, val about: String? = null, val sections: List<Section> = emptyList())
@Serializable data class Section(val title: String? = null, val about: String? = null, val blocks: List<Block> = emptyList()) {
    /** Without what this app is too old to draw. */
    val known get() = blocks.filter { it !is Block.Unknown }
}

/** Something in the library. */
@Serializable data class Thing(val kind: String, val id: Long, val name: String = "") {
    /** What the scenes with it are asked for by. Null for one that isn't found that way. */
    val field get() = when (kind) { "performer" -> "performers"; "studio" -> "studio"; "tag" -> "tags"; else -> null }
}
/** How a number is written. */
@Serializable enum class Measure { @SerialName("count") Count, @SerialName("share") Share, @SerialName("date") Date;
    fun say(v: Double): String = when (this) {
        Share -> if (v >= .1 || v == 0.0) "${(v * 100).roundToInt()}%" else "%.1f%%".format(Locale.ENGLISH, v * 100)
        Date -> DateTimeFormatter.ofPattern("d MMM yyyy", Locale.ENGLISH).withZone(ZoneOffset.UTC).format(Instant.ofEpochSecond(v.toLong()))
        Count -> if (v % 1.0 == 0.0) "%,d".format(Locale.ENGLISH, v.toLong()) else "%,.1f".format(Locale.ENGLISH, v)
    }
}

/** A row is about something in the library, or has a label. */
interface Named { val thing: Thing?; val label: String?; val name: String get() = thing?.name ?: label ?: "" }
@Serializable data class NumberOf(val label: String, val value: Double, val unit: Measure = Measure.Count)
@Serializable data class BarRow(override val thing: Thing? = null, override val label: String? = null, val note: String? = null, val values: List<Double> = emptyList()) : Named
@Serializable data class LineRow(override val thing: Thing? = null, override val label: String? = null, val note: String? = null, val value: Double? = null, val values: List<Double?> = emptyList()) : Named
@Serializable data class ChangeRow(override val thing: Thing? = null, override val label: String? = null, val from: Double, val to: Double) : Named
@Serializable data class ThingRow(val thing: Thing, val note: String? = null)
@Serializable data class SceneRow(val id: Long, val note: String? = null)

@OptIn(ExperimentalSerializationApi::class)
@Serializable @JsonClassDiscriminator("block") sealed interface Block {
    @Serializable @SerialName("text") data class Text(val text: String) : Block
    @Serializable @SerialName("numbers") data class Numbers(val numbers: List<NumberOf>) : Block
    @Serializable @SerialName("bars") data class Bars(val unit: Measure = Measure.Count, val series: List<String> = emptyList(), val rows: List<BarRow>) : Block { val most get() = most(rows.flatMap { it.values }) }
    @Serializable @SerialName("lines") data class Lines(val unit: Measure = Measure.Count, val points: List<String> = emptyList(), val rows: List<LineRow>) : Block { val most get() = most(rows.flatMap { it.values.filterNotNull() }) }
    @Serializable @SerialName("changes") data class Changes(val unit: Measure = Measure.Count, val rows: List<ChangeRow>) : Block
    @Serializable @SerialName("things") data class Things(val title: String? = null, val things: List<ThingRow>) : Block
    @Serializable @SerialName("scenes") data class Scenes(val scenes: List<SceneRow>) : Block
    /** A kind from a newer server. The rest of the page is there all the same. */
    @Serializable data object Unknown : Block
}
/** All bars and lines of a block are on one scale. */
private fun most(v: List<Double>) = v.maxOrNull()?.takeIf { it > 0 } ?: 1.0

/** Why a scene is suggested. The strongest comes first. */
@Serializable data class Reason(val why: String, val item: Ref? = null, val rating: Int? = null)
/** As the web app words it. */
fun List<Reason>.say(): String? = filter { it.item != null || it.why == "liked_before" }.take(3).mapIndexed { i, r -> val name = r.item?.name; when {
    r.why == "liked_before" -> "You liked it before"
    r.why.startsWith("favorite") -> "♥\uFE0E $name"
    r.why.startsWith("rated") -> "★ $name"
    r.why.startsWith("like_") -> (if (i == 0) "Like " else "like ") + name
    else -> "$name"
} }.joinToString(", ").ifEmpty { null }
