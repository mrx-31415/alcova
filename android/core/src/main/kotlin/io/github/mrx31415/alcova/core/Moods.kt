package io.github.mrx31415.alcova.core

import java.time.Instant
import java.time.ZoneId
import kotlinx.serialization.Serializable
import okhttp3.Cookie
import okhttp3.CookieJar
import okhttp3.HttpUrl

/** A filter for everything. Scenes is null if it no longer works, and the icon is a name that each app has a drawing for. */
@Serializable data class Mood(val id: Long, val name: String, val icon: String? = null, val scenes: Int? = null)
@Serializable data class Moods(/** The one this device is in */ val current: Long? = null, /** When it leaves that by itself, in Unix seconds */ val until: Long? = null, val moods: List<Mood> = emptyList()) {
    val now get() = moods.firstOrNull { it.id == current }
}
@Serializable data class InMood(val id: Long?, val until: Long?)

/** The next five in the morning, as in the web app: an evening often goes on past midnight. */
fun morning(now: Instant = Instant.now(), zone: ZoneId = ZoneId.systemDefault()): Long {
    val t = now.atZone(zone); val five = t.toLocalDate().atTime(5, 0).atZone(zone)
    return (if (t.isBefore(five)) five else t.toLocalDate().plusDays(1).atTime(5, 0).atZone(zone)).toEpochSecond()
}

/** While signing in is off the server knows no devices, and each says itself which mood it is in. That is the only cookie an app keeps. */
class MoodCookie(private val base: HttpUrl, private val kept: () -> String?, private val keep: (String?) -> Unit) : CookieJar {
    private fun ours(u: HttpUrl) = u.scheme == base.scheme && u.host == base.host && u.port == base.port
    override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) {
        if (ours(url)) cookies.firstOrNull { it.name == NAME }?.let { c -> keep(c.toString().takeIf { c.expiresAt > System.currentTimeMillis() }) }
    }
    override fun loadForRequest(url: HttpUrl): List<Cookie> =
        if (!ours(url)) emptyList() else listOfNotNull(kept()?.let { Cookie.parse(url, it) }?.takeIf { it.expiresAt > System.currentTimeMillis() })
    private companion object { const val NAME = "alcova_mood" }
}
