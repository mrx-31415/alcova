package io.github.mrx31415.alcova.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

// The parts of docs/v1/openapi.json that the apps use, under the same names.

@Serializable data class Status(val version: String, @SerialName("needs_setup") val needsSetup: Boolean, @SerialName("sign_in") val signIn: Boolean, @SerialName("signed_in") val signedIn: Boolean)
@Serializable data class PairDevice(val device: String)
@Serializable data class Paired(val code: String, val link: String, val secret: String, @SerialName("expires_in") val expiresIn: Int)
@Serializable data class Claim(val secret: String)
@Serializable data class Claimed(val token: String? = null)
@Serializable data class Me(val id: Long, val name: String)

@Serializable data class Ref(val id: Long, val name: String)
@Serializable data class Mine(val favorite: Boolean = false, val plays: Int = 0, val rating: Int? = null, @SerialName("resume_at") val resumeAt: Double = 0.0)
@Serializable data class Card(
    val id: Long, val title: String, val cover: String? = null, val date: String? = null, val duration: Double? = null, val height: Int? = null,
    val missing: Boolean = false, val studio: Ref? = null, val performers: List<Ref> = emptyList(), val my: Mine = Mine(),
)
@Serializable data class SceneQuery(val q: String = "", val sort: String = "date", val desc: Boolean = true, val offset: Int = 0, val limit: Int = 60, val seed: Int = 0)
@Serializable data class Page(val items: List<Card>, val total: Int, val offset: Int)

@Serializable data class Moment(val id: Long, val seconds: Double, val title: String)
@Serializable data class Cast(val id: Long, val name: String, val picture: String? = null)
@Serializable data class Scene(
    val id: Long, val title: String, val cover: String? = null, val date: String? = null, val duration: Double? = null, val height: Int? = null,
    val missing: Boolean = false, val studio: Ref? = null, val my: Mine = Mine(), val details: String? = null, val cast: List<Cast> = emptyList(),
    val tags: List<Ref> = emptyList(), @SerialName("moments_list") val moments: List<Moment> = emptyList(), val sprites: String? = null,
)

@Serializable data class Can(val hevc: Boolean, val ac3: Boolean, val direct: Boolean = true)
@Serializable data class Playback(val url: String, val how: String, val duration: Double? = null)
@Serializable data class Watched(val scene: Long, val position: Double, val watched: Double, val started: Boolean)
@Serializable data class Counted(val counted: Boolean)

@Serializable internal data class ProblemBody(val error: Info) { @Serializable data class Info(val code: String, val message: String) }
