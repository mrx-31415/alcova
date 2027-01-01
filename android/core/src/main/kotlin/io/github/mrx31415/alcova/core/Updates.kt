package io.github.mrx31415.alcova.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.OutputStream
import java.security.MessageDigest

/** A newer version of an app, among the files of Alcova's latest release. */
data class NewVersion(val version: String, val url: String, val size: Long, val sha256: String, /** What Android makes ready of it while installing, if the release has that */ val list: Listed? = null)
data class Listed(val url: String, val sha256: String)

/** Asks the public list of releases what the latest is. It is told nothing: no token, no server, not even which version asks. */
class Updates(private val http: OkHttpClient, private val latest: String) {
    @Serializable private data class Release(@SerialName("tag_name") val tag: String, val assets: List<Asset> = emptyList())
    @Serializable private data class Asset(val name: String, @SerialName("browser_download_url") val url: String, val size: Long = 0, val digest: String? = null)

    /** Null when there is none, or when its file isn't there yet: a release gets its files some minutes after it is made. */
    suspend fun look(app: String, have: String, /** Android's own number for its version */ android: Int = 0): NewVersion? = withContext(Dispatchers.IO) {
        val r = http.newCall(Request.Builder().url(latest).build()).wait().use { a -> if (!a.isSuccessful) throw IOException("The list of releases answered ${a.code}"); json.decodeFromString<Release>(a.body.string()) }
        val version = r.tag.removePrefix("v")
        val file = r.assets.firstOrNull { it.name == "$app-$version.apk" }
        val sum = file?.digest?.removePrefix("sha256:")
        // Android 12 reads it in another form, and before 9 it can't be installed along.
        val list = if (android < 28) null else r.assets.firstOrNull { it.name == "$app-$version-android${if (android < 31) 9 else 12}.dm" }
        if (file == null || sum == null || !newer(version, have)) null else NewVersion(version, file.url, file.size, sum, list?.digest?.let { Listed(list.url, it.removePrefix("sha256:")) })
    }

    /** Writes the file, and fails if it isn't the one that was announced. Who made it is up to Android, which takes only the same key. */
    suspend fun fetch(n: NewVersion, to: OutputStream, part: (Float) -> Unit) = fetch(n.url, n.size, n.sha256, to, part)
    /** The app works as well without it, only slower at first. So null if it can't be had. */
    suspend fun list(n: NewVersion): ByteArray? = n.list?.let { l -> try { ByteArrayOutputStream().also { fetch(l.url, 0, l.sha256, it) {} }.toByteArray() } catch (_: IOException) { null } }
    private suspend fun fetch(url: String, size: Long, sha256: String, to: OutputStream, part: (Float) -> Unit) = withContext(Dispatchers.IO) {
        http.newCall(Request.Builder().url(url).build()).wait().use { a ->
            if (!a.isSuccessful) throw IOException("The download answered ${a.code}")
            val sum = MessageDigest.getInstance("SHA-256"); val some = ByteArray(1 shl 16); var got = 0L; val from = a.body.byteStream()
            while (true) { ensureActive(); val k = from.read(some); if (k < 0) break; sum.update(some, 0, k); to.write(some, 0, k); got += k; if (size > 0) part((got.toFloat() / size).coerceAtMost(1f)) }
            if (sum.digest().joinToString("") { "%02x".format(it) } != sha256) throw IOException("The download arrived damaged")
        }
    }

    companion object {
        /** 0.10.0 comes after 0.9.1. Anything that isn't three numbers is never newer. */
        fun newer(a: String, b: String): Boolean {
            val (x, y) = listOf(a, b).map { v -> v.split('.').map { it.toIntOrNull() ?: return false }.also { if (it.size != 3) return false } }
            return x.zip(y).firstOrNull { (p, q) -> p != q }?.let { (p, q) -> p > q } ?: false
        }
    }
}
