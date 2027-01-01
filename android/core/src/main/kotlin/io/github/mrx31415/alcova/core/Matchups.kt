package io.github.mrx31415.alcova.core

import kotlin.math.abs
import kotlin.math.log10
import kotlin.math.roundToInt
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

// Two to choose between, as in docs/v1/plugin-picks.md. Who meets whom is worked out as in server/web/src/lib/matchups.ts.
// Everything that decides is plain data in, plain data out.

@Serializable data class Contender(val id: Long, val name: String, val picture: String? = null, val scenes: Int = 0, val favorite: Boolean = false, val rating: Int? = null)
@Serializable data class ChooseFrom(val kind: String, val favorite: Boolean? = null, val rated: Boolean? = null, val scenes: Int = 1, val performers: JsonObject? = null)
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
@Serializable data class NewPick(val request: String, val kind: String, val left: Long, val right: Long, val says: String, val scene: Long? = null, /** This was the final of a tournament between this many */ val cup: Int? = null)
@Serializable data class PickKept(val id: Long)
@Serializable data class Rung(val id: Long, val name: String, val picture: String? = null, val won: Int = 0, val lost: Int = 0, val same: Int = 0, /** Tournaments won */ val cups: Int = 0, /** The latest results, the newest last: w, l, or s for the same */ val last: String = "", val rating: Int? = null, val favorite: Boolean = false) {
    val picks get() = won + lost + same
    val record get() = listOfNotNull("$won won", "$lost lost", "$same the same".takeIf { same > 0 }).joinToString("  ·  ")
}
@Serializable data class Ladder(/** Best first */ val rungs: List<Rung> = emptyList(), val of: Int = 0, /** How many ratings follow it */ val rated: Int = 0, val follows: Boolean = false) {
    /** From 1. Null for one without a pick. */
    fun place(id: Long) = rungs.indexOfFirst { it.id == id }.takeIf { it >= 0 }?.plus(1)
}

/** How often someone won against one other. */
@Serializable data class Met(val id: Long, val name: String, val picture: String? = null, val won: Int = 0, val lost: Int = 0, val same: Int = 0)
/** What part of the ladder is shown. */
enum class Show(val label: String, val fits: (Rung) -> Boolean) {
    All("Everyone", { true }), Placed("Placed", { it.picks >= Run.PLACED }), Few("Need picks", { it.picks < Run.PLACED }), Loved("Favourites", { it.favorite }), Rated("Rated", { it.rating != null }), Cups("Trophies", { it.cups > 0 })
}
enum class Sort(val label: String, internal val by: Comparator<Pair<Int, Rung>>) {
    Place("Place", compareBy { it.first }), Name("Name", compareBy(String.CASE_INSENSITIVE_ORDER) { it.second.name }), Most("Most picks", compareByDescending { it.second.picks }),
    Share("Share won", compareByDescending<Pair<Int, Rung>> { (_, r) -> if (r.picks == 0) 0.0 else (r.won + r.same / 2.0) / r.picks }.thenByDescending { it.second.picks }), Rating("Rating", compareByDescending { it.second.rating ?: -1 })
}
/** With their places, from 1. */
fun Ladder.listed(show: Show = Show.All, sort: Sort = Sort.Place): List<Pair<Int, Rung>> = rungs.mapIndexed { i, r -> i + 1 to r }.filter { show.fits(it.second) }.sortedWith(sort.by.thenBy { it.first })

/** How far someone just went on the ladder. */
data class Moved(val id: Long, val by: Int, val first: Boolean)
fun moves(before: Ladder, after: Ladder, t: Two): List<Moved> = listOf(t.left, t.right).mapNotNull { id -> after.place(id)?.let { now -> val was = before.place(id); Moved(id, if (was == null) 0 else was - now, was == null) } }
/** One on the ladder, or how many are left out there. */
data class Step(val id: Long, val more: Int = 0)
/** The best one, and these with who is next to them. What is left out is counted, by the one before it. */
fun around(all: List<Long>, ids: List<Long>): List<Step> {
    if (all.size <= 9) return all.map { Step(it) }
    val near = ids.map(all::indexOf).filter { it >= 0 }; val out = ArrayList<Step>(); var more = 0
    fun gap(i: Int) { if (more == 1) out += Step(all[i - 1]) else if (more > 1) out += Step(all[i - more - 1], more); more = 0 }
    all.forEachIndexed { i, id -> if (i == 0 || near.any { abs(it - i) < 2 } || near.isEmpty() && i < 7) { gap(i); out += Step(id) } else more++ }
    gap(all.size); return out
}

enum class Says(val word: String) { Left("left"), Right("right"), Tie("tie"), Later("later") }
data class Two(val left: Long, val right: Long) {
    /** The same for these two, whichever side they are on. */
    val key: Pair<Long, Long> get() = minOf(left, right) to maxOf(left, right)
}
/** What is known when the next two are chosen. */
data class World(val all: List<Contender>, val ladder: List<Rung> = emptyList(), /** Who was picked of these two, 0 for both the same */ val met: Map<Pair<Long, Long>, Long> = emptyMap(), /** Were put off */ val later: Set<Pair<Long, Long>> = emptySet(), /** Pairs a plugin made ahead, best first */ val given: List<Two> = emptyList(), /** Goes along with every copy, as there can be thousands */ val by: Map<Long, Contender> = all.associateBy { it.id }) {
    private val place by lazy(LazyThreadSafetyMode.PUBLICATION) { ladder.withIndex().associate { (i, r) -> r.id to i } }
    private val picks by lazy(LazyThreadSafetyMode.PUBLICATION) { ladder.associate { it.id to it.picks } }
    fun picks(id: Long) = picks[id] ?: 0
    fun knows(t: Two, says: Says) = if (says == Says.Later) copy(later = later + t.key) else copy(met = met + (t.key to when (says) { Says.Left -> t.left; Says.Right -> t.right; else -> 0L }))
    /** Where someone stands, from 0 to 1: by the ladder, or guessed from the rating or favourite until they are on it. */
    fun stands(o: Contender): Double { val at = place[o.id]; return if (at != null) (if (ladder.size < 2) .5 else 1 - at.toDouble() / (ladder.size - 1)) else o.rating?.let { it / 100.0 } ?: if (o.favorite) .8 else .45 }
    /** Everyone in question, by how they would stand now. */
    fun order(): List<Long> = all.map { it to stands(it) }.sortedWith(compareByDescending<Pair<Contender, Double>> { it.second }.thenBy { place[it.first.id] ?: Int.MAX_VALUE }.thenByDescending { it.first.scenes }.thenBy { it.first.id }).map { it.first.id }
    /** Who the slots stand for: those likely known best. They stay the same while picking. */
    fun slots(n: Int = 100): List<Long> = all.sortedWith(compareByDescending<Contender> { it.known }.thenBy { it.id }).take(n).map { it.id }
    /** Sizes a tournament can have. */
    val fits get() = listOf(8, 16, 32).filter { all.size >= it }
}
/** How well someone is likely known, so that a question about them can be answered at a glance. */
private val Contender.known get() = (if (favorite) 2.0 else 0.0) + (if (rating != null) 1.5 else 0.0) + log10(1.0 + scenes)

enum class Mode(val label: String, val about: String) {
    Mixed("Mixed", "Those you likely know, against someone close to them"), New("New faces", "Who has the fewest picks comes first"),
    Quick("Quick round", "As many as you can in a minute, for points"), Climb("Climb", "Find one’s place with a few picks"),
    Crown("Hold the crown", "The best one against ten others"), Cup("Tournament", "Who loses is out, until one is left"),
}
/** How far one visit is, in one mode. Undo goes back to the one before. */
sealed interface Run {
    val mode: Mode; /** Picks in it */ val n: Int; val over: Boolean
    /** The next two, or null when it is over or everyone met. */
    fun ask(w: World): Two?
    fun after(w: World, t: Two, says: Says): Run

    data class Open(override val mode: Mode = Mode.Mixed, /** Who was asked about last, the newest last */ val last: List<Long> = emptyList(), val had: Set<Pair<Long, Long>> = emptySet(), override val n: Int = 0, /** The time of a quick round is up */ override val over: Boolean = false) : Run {
        override fun after(w: World, t: Two, says: Says) = copy(last = (last + t.left + t.right).takeLast(12), had = had + t.key, n = if (says == Says.Later) n else n + 1)
        override fun ask(w: World): Two? {
            if (over) return null
            val fresh = mode == Mode.New
            if (!fresh) w.given.firstOrNull { it.left in w.by && it.right in w.by && it.key !in had && it.key !in w.later && last.takeLast(2).none { x -> x == it.left || x == it.right } }?.let { return it }
            if (w.all.size < 2) return null
            // Nobody comes back soon, unless there are only a few.
            for ((i, turn) in listOf(last, last.takeLast(2), emptyList()).withIndex()) {
                if (i == 0 && w.all.size <= last.size + 4) continue
                val there = w.all.filter { it.id !in turn }
                val first = there.map { o -> val p = w.picks(o.id); o to (if (fresh) (if (p < PLACED) 100.0 - 10 * p else -p.toDouble()) + log10(1.0 + o.scenes) else o.known / (1 + p / 2.0)) * (.75 + dice(o.id, n.toLong(), had.size.toLong()) / 2) }
                    .sortedWith(compareByDescending<Pair<Contender, Double>> { it.second }.thenBy { it.first.id })
                // Then who is close to them, so that the answer isn't clear beforehand. Among new faces that is best someone with a place.
                for ((a, _) in first.take(40)) {
                    val mine = w.stands(a)
                    val best = there.filter { b -> b.id != a.id && Two(a.id, b.id).key.let { it !in had && it !in w.met && it !in w.later } }
                        .maxByOrNull { b -> (if (fresh) 1.0 + minOf(w.picks(b.id), PLACED) else .5 + b.known) / (1 + 6 * abs(mine - w.stands(b))) * (.8 + dice(a.id, b.id, n.toLong()) * .4) } ?: continue
                    return mixed(a.id, best.id)
                }
            }
            return null
        }
    }

    /** One climbs: each pick halves where their place can be, from `lo` up to and with `hi`, counted in `order` without them. */
    data class Climb(val id: Long, val order: List<Long>, val lo: Int = 0, val hi: Int = order.size, /** Left out of the ones to meet */ val not: Set<Long> = emptySet(), override val n: Int = 0) : Run {
        override val mode get() = Mode.Climb
        /** The one in the middle of what is left, or next to it when that one was left out. */
        private val rival: Long? = run { val mid = (lo + hi) / 2; (0 until hi - lo).firstNotNullOfOrNull { d -> listOf(mid - d, mid + d).firstOrNull { it in lo until hi && order[it] !in not }?.let(order::get) } }
        override val over get() = rival == null
        override fun ask(w: World) = rival?.let { mixed(id, it) }
        override fun after(w: World, t: Two, says: Says): Run {
            val i = order.indexOf(if (t.left == id) t.right else t.left)
            return when { says == Says.Later -> copy(not = not + order[i]); says == Says.Tie -> copy(lo = i, hi = i, n = n + 1); (says == Says.Left) == (t.left == id) -> copy(hi = i, n = n + 1); else -> copy(lo = i + 1, n = n + 1) }
        }
    }

    /** One has the crown and meets others, the most dangerous last. Who wins has the crown. */
    data class Crown(val id: Long, val left: List<Long>, val of: Int = left.size, override val n: Int = 0, val streak: Int = 0, val kings: List<Long> = listOf(id)) : Run {
        override val mode get() = Mode.Crown
        override val over get() = left.isEmpty()
        override fun ask(w: World) = left.firstOrNull()?.let { Two(id, it) }
        override fun after(w: World, t: Two, says: Says): Run {
            val other = if (t.left == id) t.right else t.left; val rest = left - other
            if (says == Says.Later) return copy(left = rest, of = of - 1)
            if (says == Says.Tie || (says == Says.Left) == (t.left == id)) return copy(left = rest, n = n + 1, streak = streak + if (says == Says.Tie) 0 else 1)
            // Who has the crown now needn't meet those they met before.
            val new = rest.filter { Two(other, it).key !in w.met }
            return copy(id = other, left = new, of = of - (rest.size - new.size), n = n + 1, streak = 1, kings = kings + other)
        }
    }

    /** Who loses is out. */
    data class Cup(val order: List<Long>, /** Who is still in, two and two */ val round: List<Long> = order, /** Winners of this round so far */ val through: List<Long> = emptyList(), /** Every winner, in the order of the matches */ val won: List<Long> = emptyList(), override val n: Int = 0, val lost: Long = 0, /** What was said in the final */ val final: Says? = null) : Run {
        override val mode get() = Mode.Cup
        override val over get() = round.size < 2
        val name get() = when (round.size) { 2 -> "Final"; 4 -> "Semi-finals"; 8 -> "Quarter-finals"; else -> "Last ${round.size}" }
        override fun ask(w: World) = round.drop(through.size * 2).takeIf { round.size > 1 && it.size > 1 }?.let { Two(it[0], it[1]) }
        // Both the same, or not now: the one higher up goes on.
        override fun after(w: World, t: Two, says: Says): Run = copy(n = if (says == Says.Later) n else n + 1, final = says.takeIf { round.size == 2 })
            .on(w, when (says) { Says.Left -> t.left; Says.Right -> t.right; else -> if (order.indexOf(t.left) <= order.indexOf(t.right)) t.left else t.right })
        private fun on(w: World, who: Long): Cup {
            val i = through.size * 2; val l = through + who; val out = if (round[i] == who) round[i + 1] else round[i]
            return (if (l.size * 2 >= round.size) copy(round = l, through = emptyList(), won = won + who, lost = out) else copy(through = l, won = won + who, lost = out)).settled(w)
        }
        /** What was picked before isn't asked again. Except the final: that one is always asked. */
        internal fun settled(w: World): Cup { val i = through.size * 2; val who = if (round.size > 2) w.met[Two(round[i], round[i + 1]).key] ?: 0 else 0; return if (who != 0L) on(w, who) else this }
    }

    companion object {
        /** This many picks and someone has a place that is worth something. */
        const val PLACED = 3
        private const val CHALLENGERS = 10
        fun climb(w: World, id: Long): Run = Climb(id, (if (w.ladder.size > 2) w.ladder.map { it.id }.filter { it in w.by || it == id } else w.order()) - id)
        /** The best one, or who was chosen, meets those who could take the crown. */
        fun crown(w: World, king: Long = w.order().first()): Run {
            fun threat(o: Contender) = w.stands(o) + (if (o.favorite) 1 else 0) + (o.rating?.let { maxOf(0, it - 50) / 50.0 } ?: 0.0) + log10(1.0 + o.scenes) / 2 + if (w.picks(o.id) < PLACED) .6 else .0
            val v = w.all.filter { it.id != king }.associate { it.id to threat(it) }
            return Crown(king, v.keys.sortedWith(compareBy<Long> { Two(king, it).key in w.met }.thenByDescending { v[it] }.thenBy { it }).take(CHALLENGERS).sortedBy { v[it] })
        }
        /** Neighbours meet first, so that no match is clear beforehand. `luck`: anyone, instead of the best. */
        fun cup(w: World, size: Int, luck: Long = 0): Run {
            val all = w.order(); val at = all.withIndex().associate { (i, id) -> id to i }
            return Cup((if (luck != 0L) all.sortedBy { dice(it, luck) } else all).take(size).sortedBy { at[it] }).settled(w)
        }
        /** So that who is likelier isn't always on the left. */
        private fun mixed(a: Long, b: Long) = if (dice(a + b, a xor b) < .5) Two(a, b) else Two(b, a)
        /** From 0 up to 1, the same for the same numbers, so that Undo comes back to the same. */
        internal fun dice(vararg of: Long): Double {
            var h = 0x811c9dc5.toInt()
            for (x in of) { h = (h xor (x and 0xffff).toInt()) * 16777619; h = (h xor (x ushr 16).toInt()) * 16777619 }
            h = h xor (h ushr 13); h *= 1540483477
            return (h xor (h ushr 15)).toUInt().toDouble() / 4294967296.0
        }
    }
}

/** A minute of picks for points. They count as any other pick; the points are only for fun. Fast picks in a row multiply them. */
data class Round(val ends: Long, val answers: Int = 0, val combo: Int = 0, val best: Int = 0, val score: Int = 0, val gained: Int = 0, /** The best score before this one */ val high: Int = 0, val done: Boolean = false) {
    val times get() = when { combo >= 10 -> 4; combo >= 6 -> 3; combo >= 3 -> 2; else -> 1 }
    val name get() = when (times) { 4 -> "Unstoppable"; 3 -> "On fire"; 2 -> "Hot"; else -> "" }
    val record get() = done && score > high
    /** A pick is 100, both the same 50, and up to 50 more for being fast. Not now is nothing, and ends the row. */
    fun scored(took: Long, says: Says): Round {
        val fast = took <= FAST; val pick = says == Says.Left || says == Says.Right; val r = copy(combo = if (fast && pick) combo + 1 else 0)
        val got = if (says == Says.Later) 0 else ((if (pick) 100 else 50) + if (fast) (50 * (1 - took / FAST.toDouble())).roundToInt() else 0) * r.times
        return r.copy(answers = answers + if (says == Says.Later) 0 else 1, best = maxOf(best, r.combo), score = score + got, gained = got)
    }
    companion object { const val LONG = 60_000L; private const val FAST = 4000L }
}
/** Out of whom the two are chosen, in every mode. */
@Serializable data class Among(val base: Base = Base.All, val gender: String = "", val scenes: Int = 1, /** A filter that was saved for the list of performers */ val name: String? = null, val filter: JsonObject? = null) {
    enum class Base(val label: String) { All("Everyone"), Loved("Favourites"), Others("Not favourites"), Rated("Rated"), Unrated("Not rated") }
    fun asks(kind: String) = ChooseFrom(kind, when (base) { Base.Loved -> true; Base.Others -> false; else -> null }, when (base) { Base.Rated -> true; Base.Unrated -> false; else -> null }, scenes,
        JsonObject(filter.orEmpty().filterKeys { it != "sort" && it != "desc" && it != "view" } + if (gender.isEmpty()) emptyMap() else mapOf("gender" to JsonArray(listOf(JsonPrimitive(gender))))).takeIf { kind == "performer" && it.isNotEmpty() })
    fun say(): String { val more = listOfNotNull(GENDERS[gender], "$scenes+ scenes".takeIf { scenes > 1 }, name); return (listOfNotNull(base.label.takeIf { base != Base.All || more.isEmpty() }) + more).joinToString("  ·  ") }
    companion object { val GENDERS = mapOf("FEMALE" to "Women", "MALE" to "Men", "TRANSGENDER_FEMALE" to "Trans women", "TRANSGENDER_MALE" to "Trans men", "INTERSEX" to "Intersex", "NON_BINARY" to "Non-binary") }
}
/** Something about a pick, and whether it is a reason to celebrate. */
data class Told(val text: String, val big: Boolean = false)
/** A good part of the best known ones got their places with this pick. */
fun reached(before: Ladder, after: Ladder, slots: List<Long>): Told? {
    fun placed(l: Ladder): Int { val have = l.rungs.filter { it.picks >= Run.PLACED }.mapTo(HashSet()) { it.id }; return slots.count { it in have } }
    val was = placed(before); val now = placed(after); val n = slots.size
    if (n < 8 || now <= was) return null
    return listOf(4 to "All", 3 to "Three quarters", 2 to "Half", 1 to "A quarter").firstOrNull { (q, _) -> was * 4 < q * n && now * 4 >= q * n }?.let { Told("${it.second} of your top $n placed", true) }
}
/** Picks in all that are worth a word. */
fun festive(picks: Int) = picks in setOf(25, 50, 100, 250, 500, 1000, 2500, 5000, 10_000)
/** What is worth telling about a pick, or null. */
fun tells(before: Ladder, after: Ladder, t: Two, says: Says): Told? {
    val (win, lose) = if (says == Says.Right) t.right to t.left else t.left to t.right
    val was = before.place(win); val now = after.place(win) ?: return null; val name = after.rungs[now - 1].name; val lost = before.place(lose)
    if (says != Says.Tie && now == 1 && after.rungs.size > 3 && was != 1) return Told("$name is your new #1", true)
    if (says != Says.Tie && was != null && lost != null && was - lost >= 3) return Told("$name came from #$was and beat #$lost")
    for (id in listOf(win, lose)) after.place(id)?.let { p -> if (after.rungs[p - 1].picks == Run.PLACED) return Told("${after.rungs[p - 1].name} has a place now: #$p") }
    return if (was != null && was - now >= 3) Told("$name went up ${was - now} places") else null
}
