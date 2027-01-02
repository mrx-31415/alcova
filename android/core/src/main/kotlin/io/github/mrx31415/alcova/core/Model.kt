package io.github.mrx31415.alcova.core

import java.util.Locale
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray

// The parts of docs/v1/openapi.json that the apps use, under the same names.

@Serializable data class Status(val version: String, @SerialName("needs_setup") val needsSetup: Boolean, @SerialName("sign_in") val signIn: Boolean, @SerialName("signed_in") val signedIn: Boolean)
@Serializable data class PairDevice(val device: String)
@Serializable data class Paired(val code: String, val link: String, val secret: String, @SerialName("expires_in") val expiresIn: Int)
@Serializable data class Claim(val secret: String)
@Serializable data class Claimed(val token: String? = null)
/** A plugin that is on, and what it makes: moments, recommendations and so on. */
@Serializable data class Maker(val kind: String, val plugin: String, val name: String)
@Serializable data class Me(val id: Long, val name: String, @SerialName("can_edit") val canEdit: Boolean = false, @SerialName("made_by") val madeBy: List<Maker> = emptyList(), val pages: List<MyPage> = emptyList(), val screens: List<MyScreen> = emptyList(), /** Empty on an older server */ val plugins: List<MyPlugin> = emptyList()) {
    /** What a plugin says about itself, if the server tells. */
    fun about(plugin: String) = plugins.firstOrNull { it.id == plugin }
    /** Whether a plugin belongs on a TV. It does unless it says otherwise. */
    fun onTv(plugin: String) = about(plugin)?.tv != false
    /** What plugins offer to do with something in this place: player or moment. */
    fun offers(place: String) = screens.filter { onTv(it.plugin) }.flatMap { s -> s.offers.filter { place in it.places }.map { s to it } }
}

/** A plugin that is on, for a list of them. */
@Serializable data class MyPlugin(val id: String, val name: String, /** What it is for, in a few words */ val about: String? = null, val icon: String? = null, val tv: Boolean = true)
@Serializable data class Ref(val id: Long, val name: String)
@Serializable data class Mine(val favorite: Boolean = false, val plays: Int = 0, val rating: Int? = null, @SerialName("resume_at") val resumeAt: Double = 0.0, /** How often I liked something in it */ val sparks: Int = 0)
@Serializable data class Card(
    val id: Long, val title: String, val cover: String? = null, val date: String? = null, val duration: Double? = null, val height: Int? = null,
    val missing: Boolean = false, val studio: Ref? = null, val performers: List<Ref> = emptyList(), val my: Mine = Mine(), /** Has a short clip of itself */ @SerialName("has_preview") val preview: Boolean = false,
)
@Serializable data class SceneQuery(val q: String = "", val sort: String = "date", val desc: Boolean = true, val offset: Int = 0, val limit: Int = 60, val seed: Long = 0, val filter: JsonObject? = null) {
    companion object {
        /** The scenes with one of these, and with what is below it. The field is performers, studio or tags. */
        fun with(field: String, id: Long) = SceneQuery(filter = buildJsonObject {
            put("field", field); put("op", "any"); putJsonArray("value") { add(id) }; if (field != "performers") put("children", true)
        })
    }
}
@Serializable data class Page(val items: List<Card>, val total: Int, val offset: Int)

/** Scenes the person may like. A plugin can make several lists of them; without one there is a single simple order. */
@Serializable data class Suggestion(val scene: Card, val reasons: List<Reason> = emptyList())
@Serializable data class Lane(val id: String, val name: String, val total: Int = 0, val about: String = "")
/** The plugin that can make them. The state is off, building, ready or failed. */
@Serializable data class Recommender(val plugin: String, val name: String, val state: String, val done: Double? = null, val error: String? = null)
@Serializable data class Agree(val on: Boolean)
@Serializable data class Suggestions(val items: List<Suggestion> = emptyList(), val total: Int = 0, val offset: Int = 0, val lane: String? = null, val lanes: List<Lane> = emptyList(), val by: Recommender? = null) {
    fun page() = Page(items.map { it.scene }, total, offset)
}
/** One row of them. The id is null for the simple order. */
@Serializable data class Row(val id: String?, val name: String, val total: Int, val scenes: List<Card>, /** Why a scene is in it, in words, by its id */ val why: Map<Long, String> = emptyMap(), /** What the list is, in a line */ val about: String = "")

/** What was found of one kind besides scenes and moments: a performer, a studio or a tag. */
@Serializable data class Hit(val id: Long, val name: String, val scenes: Int = 0, val picture: String? = null)
@Serializable data class Hits(val performers: List<Hit> = emptyList(), val tags: List<Hit> = emptyList(), val studios: List<Hit> = emptyList(), val scenes: Page)
@Serializable data class MomentQuery(val q: String, val limit: Int)
@Serializable data class MomentCard(val id: Long, val seconds: Double, val title: String, val scene: Card, @SerialName("end_seconds") val end: Double? = null)
@Serializable data class MomentPage(val items: List<MomentCard>, val total: Int)

@Serializable data class Moment(val id: Long, val seconds: Double, val title: String, @SerialName("end_seconds") val end: Double? = null) {
    val picture get() = "/api/v1/moments/$id/picture?w=480"
    val clip get() = "/api/v1/moments/$id/clip"
}
@Serializable data class Cast(val id: Long, val name: String, val picture: String? = null, /** When it was made */ val age: Int? = null)
@Serializable data class Rated(val rating: Int)
/** Kept as 1 to 100, so a tenth counts, and said out of 10. */
fun outOfTen(r: Int) = "${if (r % 10 == 0) "${r / 10}" else "${r / 10}.${r % 10}"}/10"

@Serializable data class MyPerson(val rating: Int? = null, val favorite: Boolean = false, val sparks: Int = 0)
/** A portrait that moves, made by a plugin. */
@Serializable data class Portrait(val src: String)
@Serializable data class PersonCard(val id: Long, val name: String, val picture: String? = null, val age: Int? = null, val scenes: Int = 0, val my: MyPerson = MyPerson(), val clip: Portrait? = null)
@Serializable data class People(val items: List<PersonCard>, val total: Int)
@Serializable data class Body(val height: String? = null, val shape: String? = null, val breasts: String? = null, val butt: String? = null)
@Serializable data class Performer(
    val id: Long, val name: String, val disambiguation: String? = null, val aliases: List<String> = emptyList(), val picture: String? = null, val birthdate: String? = null, @SerialName("death_date") val died: String? = null, val age: Int? = null,
    @SerialName("career_start") val from: String? = null, @SerialName("career_end") val until: String? = null, val country: String? = null, val ethnicity: String? = null, @SerialName("eye_color") val eyes: String? = null, @SerialName("hair_color") val hair: String? = null,
    @SerialName("height_cm") val height: Int? = null, @SerialName("weight_kg") val weight: Int? = null, val bust: Int? = null, val cup: String? = null, val waist: Int? = null, val hips: Int? = null, @SerialName("breast_type") val breasts: String? = null,
    val tattoos: String? = null, val piercings: String? = null, val details: String? = null, val body: Body = Body(), val scenes: Int = 0, val my: MyPerson = MyPerson(), val clip: Portrait? = null,
) {
    private val land get() = country?.let { if (Regex("[A-Z]{2}").matches(it)) Locale.Builder().setRegion(it).build().getDisplayCountry(Locale.ENGLISH) else it }
    /** Databases say NA where it doesn't apply. */
    private val kind get() = breasts?.takeIf { !it.equals("NA", true) }?.lowercase()?.replaceFirstChar(Char::uppercase)
    /** The first things to know, in a line. */
    val quick get() = listOfNotNull(age?.let { if (died != null) "$it at death" else "$it years" }, land, height?.let { "$it cm" })
    val also get() = aliases.take(5).joinToString().let { if (aliases.size > 5) "$it and ${aliases.size - 5} more" else it }
    /** What else is known, as on the web page. */
    val facts get() = listOfNotNull(birthdate?.let { "Born" to day(it) }, died?.let { "Died" to day(it) }, ethnicity?.let { "Ethnicity" to it }, from?.let { "Active" to "${it.take(4)} to ${until?.take(4) ?: "now"}" },
        hair?.let { "Hair" to it }, eyes?.let { "Eyes" to it }, weight?.let { "Weight" to "$it kg" }, listOfNotNull(bust?.let { "$it${cup ?: ""}" }, waist, hips).takeIf { it.isNotEmpty() }?.let { "Measurements" to it.joinToString("-") },
        kind?.let { "Breasts" to it }, body.shape?.let { "Shape" to it }, tattoos?.let { "Tattoos" to it }, piercings?.let { "Piercings" to it }).filter { it.second.isNotBlank() }
}
private val MONTHS = listOf("Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec")
/** 16 Oct 2023. Of some only the year is known, or the month. */
fun day(d: String): String { val p = d.split('-'); return listOfNotNull(p.getOrNull(2)?.toIntOrNull()?.takeIf { it > 0 }?.toString(), p.getOrNull(1)?.toIntOrNull()?.let { MONTHS.getOrNull(it - 1) }, p[0]).joinToString(" ") }
@Serializable data class Scene(
    val id: Long, val title: String, val cover: String? = null, val date: String? = null, val duration: Double? = null, val height: Int? = null,
    val missing: Boolean = false, val studio: Ref? = null, val my: Mine = Mine(), val details: String? = null, val cast: List<Cast> = emptyList(),
    val tags: List<Ref> = emptyList(), @SerialName("moments_list") val moments: List<Moment> = emptyList(), val sprites: String? = null,
)

/** What a list already told, so a scene's page has something to show at once. */
fun Card.asScene() = Scene(id, title, cover, date, duration, height, missing, studio, my, cast = performers.map { Cast(it.id, it.name) })

@Serializable data class Can(val hevc: Boolean, val ac3: Boolean, val direct: Boolean = true)
@Serializable data class Playback(val url: String, val how: String, val duration: Double? = null)
@Serializable data class Watched(val scene: Long, val position: Double, val watched: Double, val started: Boolean)
@Serializable data class Counted(val counted: Boolean)

@Serializable internal data class ProblemBody(val error: Info) { @Serializable data class Info(val code: String, val message: String) }
