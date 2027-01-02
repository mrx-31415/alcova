package io.github.mrx31415.alcova.core

import kotlinx.serialization.Serializable

/** I liked this, just now: a scene, with where the video was, or a performer. `request` is its own name, so sending it again counts once. */
@Serializable data class NewSpark(val request: String, val scene: Long? = null, val performer: Long? = null, val seconds: Double? = null)
@Serializable data class SparkKept(val id: Long)
@Serializable data class Whose(val sparks: List<Long>, val performer: Long?)
/** Sparks close together in a video. The picture and the clip start at `from`, a little before the first. */
@Serializable data class SparkPlace(val id: Long, val seconds: Double, val from: Double, val sparks: Int, val performers: List<Long> = emptyList(), val scene: Card) {
    val picture get() = "/api/v1/me/sparks/$id/picture?at=$from&w=480"
    val clip get() = "/api/v1/me/sparks/$id/clip?at=$from"
}
@Serializable data class SparkPlaces(val total: Int = 0, val items: List<SparkPlace> = emptyList())
fun sparks(n: Int) = if (n == 1) "1 spark" else "$n sparks"

/** Whether two presses are about the same part, as in the web app. */
fun together(a: Double?, b: Double?) = if (a == null || b == null) a == b else kotlin.math.abs(a - b) <= 15

/** A place in a video to go to: a moment, or where sparks were given. */
class Stop(val key: String, val title: String, /** Where it is on the line */ val seconds: Double, /** Where it plays from */ val from: Double, val picture: String, val clip: String, val spark: SparkPlace? = null)
fun stops(moments: List<Moment>, places: List<SparkPlace>): List<Stop> =
    (moments.map { Stop("m${it.id}", it.title, it.seconds, it.seconds, it.picture, it.clip) } + places.map { Stop("s${it.id}", sparks(it.sparks), it.seconds, it.from, it.picture, it.clip, it) }).sortedBy { it.seconds }

/** What a button of the remote does when it is held during a video. */
enum class Hold(val says: String) { Spark("Spark"), More("Plugin menu"), Favourite("Favourite"), Nothing("Nothing") }
enum class Held(val button: String, val usual: Hold) { Ok("OK", Hold.Spark), Up("↑", Hold.Nothing), Down("↓", Hold.More) }

/** Tells a short press of a button from a long one: what a short one does waits until it is let go. */
class Presses<K> {
    private var down: K? = null; private var done = false
    /** A button that does something else when held went down, or is still down. True when it has just been held for long enough. */
    fun pressed(key: K, repeat: Int): Boolean { if (repeat == 0) { down = key; done = false; return false }; if (down != key || done) return false; done = true; return true }
    /** True if that was a short press that began here. */
    fun released(key: K): Boolean { val short = down == key && !done; if (down == key) down = null; return short }
}
