package io.github.mrx31415.alcova.core

import android.content.Context
import java.io.File
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

/** Which server, and this device's token for it. In the app's private storage, which is left out of backups. */
class Keep(context: Context) {
    private val p = context.getSharedPreferences("alcova", Context.MODE_PRIVATE)
    @PublishedApi internal val folder = File(context.cacheDir, "last")
    val server: HttpUrl? get() = p.getString("server", null)?.toHttpUrlOrNull()
    val token: String? get() = p.getString("token", null)
    /** It was in before, so the next start needn't wait for the server's answer. */
    var entered: Boolean get() = p.getBoolean("entered", false); set(v) { p.edit().putBoolean("entered", v).apply() }
    fun server(u: HttpUrl?) { val (t, l) = theme to light; val look = lookForNew; val holds = Held.entries.associateWith { p.getString("hold-${it.name}", null) }; folder.deleteRecursively(); p.edit().clear().putString("theme", t).putBoolean("light", l).putBoolean("look", look).apply { for ((h, v) in holds) putString("hold-${h.name}", v); if (u != null) putString("server", u.toString()) }.apply() }
    fun token(t: String?) { if (t == null) { folder.deleteRecursively(); entered = false; mood = null }; p.edit().apply { if (t == null) remove("token") else putString("token", t) }.apply() }

    /** The mood this device is in, as the server wants to be told while signing in is off. */
    var mood: String? get() = p.getString("mood", null); set(v) { p.edit().apply { if (v == null) remove("mood") else putString("mood", v) }.apply() }
    /** What pages showed last time may not be for now. */
    fun clean() { folder.deleteRecursively() }

    /** How this device looks. It stays when the server changes. */
    var theme: String? get() = p.getString("theme", null); set(v) { p.edit().putString("theme", v).apply() }
    var light: Boolean get() = p.getBoolean("light", false); set(v) { p.edit().putBoolean("light", v).apply() }

    /** What the buttons of the remote do when held during a video. It stays too. */
    fun hold(h: Held) = Hold.entries.firstOrNull { it.name == p.getString("hold-${h.name}", null) } ?: h.usual
    fun hold(h: Held, does: Hold) { p.edit().putString("hold-${h.name}", does.name).apply() }

    /** Whether the app asks once a day if there is a newer one. */
    var lookForNew: Boolean get() = p.getBoolean("look", true); set(v) { p.edit().putBoolean("look", v).apply() }

    /** The code that opens the app, not as it is but so that it can be recognised. */
    var lock: String? get() = p.getString("lock", null); set(v) { p.edit().apply { if (v == null) remove("lock") else putString("lock", v) }.apply() }
    /** It is a pattern to draw, not a code to type. */
    var pattern: Boolean get() = p.getBoolean("pattern", false); set(v) { p.edit().putBoolean("pattern", v).apply() }
    /** Wrong codes in a row, and until when no other is taken. Kept, or starting the app again would be a way around it. */
    var wrong: Int get() = p.getInt("wrong", 0); set(v) { p.edit().putInt("wrong", v).apply() }
    var waitUntil: Long get() = p.getLong("wait", 0); set(v) { p.edit().putLong("wait", v).apply() }

    /** What a page showed last time. It is shown again at once, and replaced when the server has answered. */
    inline fun <reified T> last(name: String): T? = runCatching { json.decodeFromString<T>(File(folder, name).readText()) }.getOrNull()
    inline fun <reified T> remember(name: String, what: T) { runCatching { folder.mkdirs(); val f = File(folder, "$name.new"); f.writeText(json.encodeToString(what)); f.renameTo(File(folder, name)) } }
}
