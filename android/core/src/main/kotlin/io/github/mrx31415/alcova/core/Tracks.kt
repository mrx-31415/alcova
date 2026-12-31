package io.github.mrx31415.alcova.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlin.math.ceil
import kotlin.math.min
import kotlin.math.roundToInt

/** One thing a plugin saw in a video, and when. */
@Serializable data class Track(
    val label: String, val color: String? = null, val tag: Ref? = null, /** Something beside what happens, such as clothes */ val detail: Boolean = false,
    /** When it is first clearly seen */ val first: Double? = null, val blocks: List<List<Double>> = emptyList(), /** 0 to 100 every `spacing` seconds, -1 where it couldn't tell */ val scores: List<Int> = emptyList(),
) {
    val name get() = tag?.name ?: label
    /** Where its stretches are gone to. The first begins where it is clearly seen. */
    val starts: List<Double> get() = if (blocks.isEmpty()) listOfNotNull(first) else blocks.mapIndexed { i, b -> if (i == 0 && first != null) first else b[0] }
    fun on(t: Double) = blocks.any { t >= it[0] && t < it[1] }
    /** The stretch at a time, or else the next one, or the last. */
    fun at(t: Double): Int { val i = blocks.indexOfFirst { t < it[1] }; return if (i >= 0) i else (starts.size - 1).coerceAtLeast(0) }
    internal fun score(t: Double, step: Double) = scores.getOrNull((t / step).roundToInt().coerceIn(0, (scores.size - 1).coerceAtLeast(0))) ?: -1
}
@Serializable data class Tracks(val plugin: String? = null, val spacing: Double = 0.0, val rows: List<Track> = emptyList(), /** How far it has looked, while it looks */ val upto: Double? = null) {
    /** What happens first comes first, and what is beside it comes last. */
    val seen: List<Track> get() = rows.filter { it.blocks.isNotEmpty() || it.first != null }.sortedWith(compareBy({ it.detail }, { it.first ?: Double.MAX_VALUE }))
}
class Part(val track: Track, val from: Double, var to: Double)

/** One line for the whole video: what there is most of at each time, as in the web app's acts.ts. It stays with one while that lasts,
 *  and goes to another once that was surer for half a minute, so two at the same time don't make it flicker. */
fun Tracks.mostly(length: Double): List<Part> {
    val step = spacing; val rows = seen.filter { !it.detail }; val out = mutableListOf<Part>()
    if (step <= 0 || length <= 0) return out
    val need = (min(30.0, length / 20) / step).roundToInt().coerceAtLeast(1)
    var now: Track? = null; var rival: Track? = null; var since = 0.0; var lead = 0
    for (i in 0 until ceil(length / step).toInt()) {
        val t = i * step; val mid = min(length, t + step / 2)
        val best = rows.filter { it.on(mid) }.maxByOrNull { it.score(t, step) }
        if (best == null) { now = null; rival = null; continue }
        var from = t
        if (now == null || !now.on(mid)) { now = best; rival = null }
        else if (best === now) rival = null
        else {
            if (best !== rival) { rival = best; since = t; lead = 0 }
            if (++lead >= need) {
                now = best; rival = null; from = since
                out.lastOrNull()?.let { it.to = min(it.to, from); if (it.to <= it.from) out.removeAt(out.lastIndex) }
            }
        }
        val to = min(length, t + step); val last = out.lastOrNull()
        if (last != null && last.track === now && last.to >= from) last.to = to else out += Part(now, from, to)
    }
    return out
}

@Serializable enum class Looking { @SerialName("no") No, @SerialName("waiting") Waiting, @SerialName("working") Working, @SerialName("failed") Failed, @SerialName("done") Done }
@Serializable data class FoundMoment(val id: Long, val seconds: Double, val label: String, val tag: Ref? = null, val sure: Double? = null) { val name get() = tag?.name ?: label }
@Serializable data class FoundTag(val label: String)
/** What a plugin found in a scene, and how far it is with looking. */
@Serializable data class Finds(
    val plugin: String? = null, val looking: Looking = Looking.No, val done: Double? = null, val ahead: Int = 0, val held: String? = null, val paused: Boolean = false, val changed: Boolean = false,
    val error: String? = null, val moments: List<FoundMoment> = emptyList(), val tags: List<FoundTag> = emptyList(),
) {
    val busy get() = looking == Looking.Waiting || looking == Looking.Working
    /** What it is doing, or why it isn't. */
    fun says(): String { val who = plugin ?: "The plugin"; return when (looking) {
        Looking.No -> "$who hasn't looked at this scene yet"
        Looking.Working -> "$who is looking" + (done?.let { ", ${(it * 100).toInt()}%" } ?: "")
        Looking.Failed -> "It didn't work" + (error?.let { ": $it" } ?: "")
        Looking.Done -> when { moments.isEmpty() && tags.isEmpty() -> "Nothing waits for an answer"; else -> listOfNotNull(some(moments.size, "moment"), some(tags.size, "tag")).joinToString(" and ") + " to add, in a browser" }
        Looking.Waiting -> when {
            held == "off" -> "$who is off, so this waits"
            held == "no_machine" -> "No machine is chosen to run $who, so this waits"
            held == "asleep" -> "The machine that runs $who is asleep or off, so this waits"
            held != null -> "$who can't start, so this waits"
            paused -> "Work in the background is paused, so this waits"
            ahead > 0 -> "Waiting for " + if (ahead == 1) "1 other scene" else "$ahead other scenes"
            else -> "Waiting for $who to start"
        }
    } }
    private fun some(n: Int, what: String) = when (n) { 0 -> null; 1 -> "1 $what"; else -> "$n ${what}s" }
}
