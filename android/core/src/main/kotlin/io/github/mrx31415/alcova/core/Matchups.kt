package io.github.mrx31415.alcova.core

import kotlin.math.abs
import kotlin.math.log10
import kotlinx.serialization.Serializable

// Two to choose between, as in docs/v1/plugin-picks.md. Who meets whom is worked out as in server/web/src/lib/matchups.ts, for its
// modes "mixed" and "new faces". Everything that decides is plain data in, plain data out.

@Serializable data class Contender(val id: Long, val name: String, val picture: String? = null, val scenes: Int = 0, val favorite: Boolean = false, val rating: Int? = null)
@Serializable data class ChooseFrom(val kind: String)
/** `met` has the two and who was picked last. */
@Serializable data class ChoicesFrom(val all: List<Contender>, val met: List<List<Long>> = emptyList(), val later: List<List<Long>> = emptyList())
@Serializable data class PairSide(val id: Long, val name: String, val picture: String? = null, val scenes: List<Card> = emptyList())
@Serializable data class Pair2(val left: PairSide, val right: PairSide, /** The one both are in, if it is about that */ val scene: Card? = null) {
    val two get() = Two(left.id, right.id)
    /** With this one on the left. */
    fun facing(t: Two) = if (left.id == t.left) this else copy(left = right, right = left)
}
@Serializable data class PairsNext(val pairs: List<Pair2> = emptyList(), val picked: Int = 0)
@Serializable data class ShowPairs(val kind: String, val pairs: List<List<Long>>)
@Serializable data class NotNow(val kind: String, val left: Long, val right: Long, val back: Boolean = false)
/** The request is this app's own name for it, so that sending it again counts once. */
@Serializable data class NewPick(val request: String, val kind: String, val left: Long, val right: Long, val says: String, val scene: Long? = null)
@Serializable data class PickKept(val id: Long)
@Serializable data class Rung(val id: Long, val name: String, val picture: String? = null, val won: Int = 0, val lost: Int = 0, val same: Int = 0) {
    val picks get() = won + lost + same
    val record get() = listOfNotNull("$won won", "$lost lost", "$same the same".takeIf { same > 0 }).joinToString("  ·  ")
}
@Serializable data class Ladder(/** Best first */ val rungs: List<Rung> = emptyList(), val of: Int = 0, /** How many ratings follow it */ val rated: Int = 0, val follows: Boolean = false) {
    /** From 1. Null for one without a pick. */
    fun place(id: Long) = rungs.indexOfFirst { it.id == id }.takeIf { it >= 0 }?.plus(1)
}

enum class Says(val word: String) { Left("left"), Right("right"), Tie("tie"), Later("later") }
data class Two(val left: Long, val right: Long) {
    /** The same for these two, whichever side they are on. */
    val key: Pair<Long, Long> get() = minOf(left, right) to maxOf(left, right)
}
/** What is known when the next two are chosen. */
data class World(val all: List<Contender>, val ladder: List<Rung> = emptyList(), /** Were picked between */ val met: Set<Pair<Long, Long>> = emptySet(), /** Were put off */ val later: Set<Pair<Long, Long>> = emptySet(), /** Pairs a plugin made ahead, best first */ val given: List<Two> = emptyList()) {
    fun knows(t: Two, says: Says) = if (says == Says.Later) copy(later = later + t.key) else copy(met = met + t.key)
}
/** What was asked on this visit. */
data class Run(/** Those with the fewest picks first */ val fresh: Boolean = false, val last: List<Long> = emptyList(), val had: Set<Pair<Long, Long>> = emptySet(), val n: Int = 0) {
    fun after(t: Two, says: Says) = copy(last = (last + t.left + t.right).takeLast(12), had = had + t.key, n = if (says == Says.Later) n else n + 1)

    /** The next two, or null when everyone met. */
    fun ask(w: World): Two? {
        val ids = w.all.mapTo(HashSet()) { it.id }
        if (!fresh) w.given.firstOrNull { it.left in ids && it.right in ids && it.key !in had && it.key !in w.later && last.takeLast(2).none { x -> x == it.left || x == it.right } }?.let { return it }
        if (w.all.size < 2) return null
        val place = w.ladder.withIndex().associate { (i, r) -> r.id to i }; val picks = w.ladder.associate { it.id to it.picks }
        fun n(o: Contender) = picks[o.id] ?: 0
        /** Where someone stands, from 0 to 1, or would by their rating. */
        fun stands(o: Contender): Double { val at = place[o.id]; return if (at != null) (if (w.ladder.size < 2) .5 else 1 - at.toDouble() / (w.ladder.size - 1)) else o.rating?.let { it / 100.0 } ?: if (o.favorite) .8 else .45 }
        /** How well someone is likely known, so that it can be answered at a glance. */
        fun known(o: Contender) = (if (o.favorite) 2.0 else 0.0) + (if (o.rating != null) 1.5 else 0.0) + log10(1.0 + o.scenes)
        // Nobody comes back soon, unless there are only a few.
        for ((i, turn) in listOf(last, last.takeLast(2), emptyList()).withIndex()) {
            if (i == 0 && w.all.size <= last.size + 4) continue
            val there = w.all.filter { it.id !in turn }
            val first = there.map { o -> o to (if (fresh) (if (n(o) < PLACED) 100.0 - 10 * n(o) else -n(o).toDouble()) + log10(1.0 + o.scenes) else known(o) / (1 + n(o) / 2.0)) * (.75 + dice(o.id, n.toLong(), had.size.toLong()) / 2) }
                .sortedWith(compareByDescending<Pair<Contender, Double>> { it.second }.thenBy { it.first.id })
            // Then who is close to them, so that the answer isn't clear beforehand. Among new faces that is best someone with a place.
            for ((a, _) in first.take(40)) {
                val mine = stands(a)
                val best = there.filter { b -> b.id != a.id && Two(a.id, b.id).key.let { it !in had && it !in w.met && it !in w.later } }
                    .maxByOrNull { b -> (if (fresh) 1.0 + minOf(n(b), PLACED) else .5 + known(b)) / (1 + 6 * abs(mine - stands(b))) * (.8 + dice(a.id, b.id, n.toLong()) * .4) } ?: continue
                // So that who is likelier isn't always on the left.
                return if (dice(a.id + best.id, a.id xor best.id) < .5) Two(a.id, best.id) else Two(best.id, a.id)
            }
        }
        return null
    }
    companion object {
        /** This many picks and someone has a place that is worth something. */
        const val PLACED = 3
        /** From 0 up to 1, the same for the same numbers, so that Undo comes back to the same. */
        internal fun dice(vararg of: Long): Double {
            var h = 0x811c9dc5.toInt()
            for (x in of) { h = (h xor (x and 0xffff).toInt()) * 16777619; h = (h xor (x ushr 16).toInt()) * 16777619 }
            h = h xor (h ushr 13); h *= 1540483477
            return (h xor (h ushr 15)).toUInt().toDouble() / 4294967296.0
        }
    }
}
/** What is worth telling about a pick, or null. */
fun tells(before: Ladder, after: Ladder, t: Two, says: Says): String? {
    val (win, lose) = if (says == Says.Right) t.right to t.left else t.left to t.right
    val was = before.place(win); val now = after.place(win) ?: return null; val name = after.rungs[now - 1].name; val lost = before.place(lose)
    if (says != Says.Tie && now == 1 && after.rungs.size > 3 && was != 1) return "$name is your new #1"
    if (says != Says.Tie && was != null && lost != null && was - lost >= 3) return "$name came from #$was and beat #$lost"
    for (id in listOf(win, lose)) after.place(id)?.let { p -> if (after.rungs[p - 1].picks == Run.PLACED) return "${after.rungs[p - 1].name} has a place now: #$p" }
    return if (was != null && was - now >= 3) "$name went up ${was - now} places" else null
}
