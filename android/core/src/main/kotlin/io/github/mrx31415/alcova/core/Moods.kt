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

/** One of a person's ways in, with its own history, ratings and moods. */
@Serializable data class Profile(val id: Long, val name: String, val icon: String? = null)
@Serializable data class Profiles(/** The one this device is in */ val current: Long, val profiles: List<Profile> = emptyList()) {
    val now get() = profiles.firstOrNull { it.id == current }
}
@Serializable data class InProfile(val id: Long)

/** While signing in is off the server knows no devices, and each says itself which mood and profile it is in. Those are the only cookies an app keeps, a line for each. */
class DeviceCookies(private val base: HttpUrl, private val kept: () -> String?, private val keep: (String?) -> Unit) : CookieJar {
    private fun ours(u: HttpUrl) = u.scheme == base.scheme && u.host == base.host && u.port == base.port
    private fun all() = kept().orEmpty().lines().mapNotNull { Cookie.parse(base, it) }.filter { it.expiresAt > System.currentTimeMillis() }
    @Synchronized override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) {
        val new = cookies.filter { it.name in NAMES }; if (!ours(url) || new.isEmpty()) return
        val now = all().filter { old -> new.none { it.name == old.name } } + new.filter { it.expiresAt > System.currentTimeMillis() }
        keep(now.joinToString("\n").ifEmpty { null })
    }
    override fun loadForRequest(url: HttpUrl): List<Cookie> = if (ours(url)) all() else emptyList()
    private companion object { val NAMES = setOf("alcova_mood", "alcova_profile") }
}
