package io.github.mrx31415.alcova.core

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// The parts of docs/v1/openapi.json that the apps use, under the same names.

@Serializable data class Status(val version: String, @SerialName("needs_setup") val needsSetup: Boolean, @SerialName("sign_in") val signIn: Boolean, @SerialName("signed_in") val signedIn: Boolean)
@Serializable data class PairDevice(val device: String)
@Serializable data class Paired(val code: String, val link: String, val secret: String, @SerialName("expires_in") val expiresIn: Int)
@Serializable data class Claim(val secret: String)
@Serializable data class Claimed(val token: String? = null)
/** A plugin that is on, and what it makes: moments, recommendations and so on. */
@Serializable data class Maker(val kind: String, val plugin: String, val name: String)
@Serializable data class Me(val id: Long, val name: String, @SerialName("can_edit") val canEdit: Boolean = false, @SerialName("made_by") val madeBy: List<Maker> = emptyList(), val pages: List<MyPage> = emptyList())

@Serializable data class Ref(val id: Long, val name: String)
@Serializable data class Mine(val favorite: Boolean = false, val plays: Int = 0, val rating: Int? = null, @SerialName("resume_at") val resumeAt: Double = 0.0)
@Serializable data class Card(
    val id: Long, val title: String, val cover: String? = null, val date: String? = null, val duration: Double? = null, val height: Int? = null,
    val missing: Boolean = false, val studio: Ref? = null, val performers: List<Ref> = emptyList(), val my: Mine = Mine(),
)
@Serializable data class SceneQuery(val q: String = "", val sort: String = "date", val desc: Boolean = true, val offset: Int = 0, val limit: Int = 60, val seed: Int = 0, val filter: JsonObject? = null) {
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
@Serializable data class Lane(val id: String, val name: String, val total: Int = 0)
@Serializable data class Suggestions(val items: List<Suggestion> = emptyList(), val total: Int = 0, val offset: Int = 0, val lane: String? = null, val lanes: List<Lane> = emptyList()) {
    fun page() = Page(items.map { it.scene }, total, offset)
}
/** One row of them. The id is null for the simple order. */
@Serializable data class Row(val id: String?, val name: String, val total: Int, val scenes: List<Card>, /** Why a scene is in it, in words, by its id */ val why: Map<Long, String> = emptyMap())

/** What was found of one kind besides scenes and moments: a performer, a studio or a tag. */
@Serializable data class Hit(val id: Long, val name: String, val scenes: Int = 0, val picture: String? = null)
@Serializable data class Hits(val performers: List<Hit> = emptyList(), val tags: List<Hit> = emptyList(), val studios: List<Hit> = emptyList(), val scenes: Page)
@Serializable data class MomentQuery(val q: String, val limit: Int)
@Serializable data class MomentCard(val id: Long, val seconds: Double, val title: String, val scene: Card)
@Serializable data class MomentPage(val items: List<MomentCard>, val total: Int)

@Serializable data class Moment(val id: Long, val seconds: Double, val title: String)
@Serializable data class Cast(val id: Long, val name: String, val picture: String? = null, /** When it was made */ val age: Int? = null)
@Serializable data class PeopleQuery(val sort: String = "scenes", val desc: Boolean? = null, val favorites: Boolean = false, val offset: Int = 0, val limit: Int = 60)
@Serializable data class PersonCard(val id: Long, val name: String, val picture: String? = null, val scenes: Int = 0, val my: Mine = Mine())
@Serializable data class People(val items: List<PersonCard>, val total: Int)
@Serializable data class Rated(val rating: Int)
@Serializable data class Body(val breasts: String? = null, val butt: String? = null, val height: String? = null, val shape: String? = null)
@Serializable data class Performer(
    val id: Long, val name: String, val picture: String? = null, val disambiguation: String? = null, val aliases: List<String> = emptyList(), val scenes: Int = 0, val my: Mine = Mine(), val age: Int? = null,
    val birthdate: String? = null, @SerialName("death_date") val died: String? = null, val country: String? = null, val ethnicity: String? = null, @SerialName("career_start") val from: String? = null, @SerialName("career_end") val until: String? = null,
    @SerialName("hair_color") val hair: String? = null, @SerialName("eye_color") val eyes: String? = null, @SerialName("height_cm") val height: Int? = null, @SerialName("weight_kg") val weight: Int? = null, val body: Body = Body(),
    val bust: Int? = null, val cup: String? = null, val waist: Int? = null, val hips: Int? = null, @SerialName("breast_type") val breasts: String? = null, val tattoos: String? = null, val piercings: String? = null, val details: String? = null, val links: List<String> = emptyList(),
) {
    /** The databases say NA for men. */
    private val kind get() = breasts?.takeIf { it.uppercase() != "NA" }?.lowercase()?.replaceFirstChar(Char::uppercase)
    /** What is known, in the order of the web app. */
    fun facts(): List<Pair<String, String>> = listOf(
        "Born" to birthdate?.let(::day), "Died" to died?.let(::day), "Country" to land, "Ethnicity" to ethnicity, "Active" to from?.let { "${it.take(4)} to ${until?.take(4) ?: "now"}" }, "Hair" to hair, "Eyes" to eyes,
        "Height" to height?.let { listOfNotNull("$it cm", body.height?.lowercase()).joinToString() }, "Weight" to weight?.let { "$it kg" }, "Bust" to bust?.let { "$it${cup ?: ""}" }, "Waist" to waist?.toString(), "Hips" to hips?.toString(),
        "Shape" to body.shape, "Breasts" to listOfNotNull(body.breasts, kind).joinToString().ifEmpty { null }, "Butt" to body.butt, "Tattoos" to tattoos, "Piercings" to piercings,
    ).mapNotNull { (k, v) -> v?.takeIf(String::isNotBlank)?.let { k to it } }
    val land get() = country?.let { java.util.Locale.Builder().setRegion(it.uppercase()).build().getDisplayCountry(java.util.Locale.ENGLISH).ifEmpty { it } }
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
