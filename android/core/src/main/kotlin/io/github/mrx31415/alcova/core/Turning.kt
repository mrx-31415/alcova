package io.github.mrx31415.alcova.core

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.hypot
import kotlin.math.round

/** How fast it goes, and how far from the middle that circle reaches, in dp. A fingertip has to fit in the small one. */
enum class Speed(val to: Float, val lap: Double) { Fine(36f, 10.0), Coarse(72f, 45.0) }

/** Going through a video with a finger that turns around where it was put down, as lib/jump.ts does in the web app. The closer to the middle, the finer. */
class Turning(val start: Double, private val length: Double) {
    var at = start; private set
    /** Null right at the middle, where a finger only trembles. */
    var speed: Speed? = null; private set
    private var angle: Double? = null

    /** The finger is so far from the middle now, in dp. */
    fun to(x: Float, y: Float) {
        val r = hypot(x, y)
        // The edge has to be crossed clearly, so that a turn along it doesn't switch back and forth.
        val edge = Speed.Fine.to + when (speed) { Speed.Fine -> 8; Speed.Coarse -> -8; null -> 0 }
        speed = if (r < 12) null else if (r >= edge) Speed.Coarse else Speed.Fine
        val now = atan2(y, x).toDouble(); val before = angle; val s = speed
        if (s != null && before != null) { val d = (now - before) / (2 * PI); at = (at + (d - round(d)) * s.lap).coerceIn(0.0, (length - 0.2).coerceAtLeast(0.0)) }
        angle = if (s == null) null else now
    }
}
/** +4.2 s, −1:05 */
fun signed(s: Double): String { val a = abs(s); return (if (s < 0) "−" else "+") + if (a < 60) (if (a < 10) "%.1f s".format(java.util.Locale.ROOT, a) else "${round(a).toInt()} s") else time(a) }

/** The dots of a pattern, 1 to 9 by row, with one more on it. A dot that lies right between two is joined as well, so what one sees is what counts. */
fun joined(dots: String, next: Char): String {
    if (next in dots) return dots
    val a = (dots.lastOrNull() ?: return "$next") - '1'; val b = next - '1'
    val mid = if ((a / 3 + b / 3) % 2 == 0 && (a % 3 + b % 3) % 2 == 0) '1' + ((a / 3 + b / 3) / 2 * 3 + (a % 3 + b % 3) / 2) else null
    return dots + (if (mid != null && mid !in dots) "$mid" else "") + next
}
