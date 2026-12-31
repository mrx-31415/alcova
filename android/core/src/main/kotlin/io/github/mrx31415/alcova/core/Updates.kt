package io.github.mrx31415.alcova.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException
import java.io.OutputStream
import java.security.MessageDigest

/** A newer version of an app, among the files of Alcova's latest release. */
data class NewVersion(val version: String, val url: String, val size: Long, val sha256: String)

/** Asks the public list of releases what the latest is. It is told nothing: no token, no server, not even which version asks. */
class Updates(private val http: OkHttpClient, private val latest: String) {
    @Serializable private data class Release(@SerialName("tag_name") val tag: String, val assets: List<Asset> = emptyList())
    @Serializable private data class Asset(val name: String, @SerialName("browser_download_url") val url: String, val size: Long = 0, val digest: String? = null)

    /** Null when there is none, or when its file isn't there yet: a release gets its files some minutes after it is made. */
    suspend fun look(app: String, have: String): NewVersion? = withContext(Dispatchers.IO) {
        val r = http.newCall(Request.Builder().url(latest).build()).wait().use { a -> if (!a.isSuccessful) throw IOException("The list of releases answered ${a.code}"); json.decodeFromString<Release>(a.body.string()) }
        val version = r.tag.removePrefix("v")
        val file = r.assets.firstOrNull { it.name == "$app-$version.apk" }
        val sum = file?.digest?.removePrefix("sha256:")
        if (file == null || sum == null || !newer(version, have)) null else NewVersion(version, file.url, file.size, sum)
    }

    /** Writes the file, and fails if it isn't the one that was announced. Who made it is up to Android, which takes only the same key. */
    suspend fun fetch(n: NewVersion, to: OutputStream, part: (Float) -> Unit) = withContext(Dispatchers.IO) {
        http.newCall(Request.Builder().url(n.url).build()).wait().use { a ->
            if (!a.isSuccessful) throw IOException("The download answered ${a.code}")
            val sum = MessageDigest.getInstance("SHA-256"); val some = ByteArray(1 shl 16); var got = 0L; val from = a.body.byteStream()
            while (true) { ensureActive(); val k = from.read(some); if (k < 0) break; sum.update(some, 0, k); to.write(some, 0, k); got += k; if (n.size > 0) part((got.toFloat() / n.size).coerceAtMost(1f)) }
            if (sum.digest().joinToString("") { "%02x".format(it) } != n.sha256) throw IOException("The download arrived damaged")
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
