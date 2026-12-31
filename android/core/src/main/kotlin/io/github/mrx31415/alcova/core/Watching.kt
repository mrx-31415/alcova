package io.github.mrx31415.alcova.core

import kotlin.math.abs

/** Adds up what is really watched, and says when the server should hear about it. */
class Watching(private val scene: Long, private val resumeAt: Double) {
    private var watched = 0.0
    private var started = true
    private var last: Long? = null
    /** Call it about every second with a clock in milliseconds. */
    fun tick(now: Long, playing: Boolean, position: Double): Watched? {
        val before = last
        last = if (playing) now else null
        if (playing && before != null) watched += (now - before) / 1000.0
        return if (watched >= 10) report(position) else null
    }
    private var told = -1.0
    /** When it pauses, ends or is left. A short look from the start doesn't lose where one was.
     *  `leaving`: also where someone went without watching, such as while it was paused. */
    fun report(position: Double, leaving: Boolean = false): Watched? {
        if (watched <= 0 && (!leaving || started || abs(position - told) < 1) || started && resumeAt > 0 && watched < 10) return null
        return Watched(scene, position, Math.round(watched * 10) / 10.0, started).also { watched = 0.0; started = false; told = position }
    }
}

/** How far one press on left or right goes, while the button is held longer and longer. */
fun step(repeat: Int): Int = when { repeat < 8 -> 10; repeat < 24 -> 30; else -> 90 }

/** 1:02:03, or 2:03 */
fun time(seconds: Double): String {
    val s = seconds.toLong().coerceAtLeast(0)
    return if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
}
