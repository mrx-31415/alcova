package io.github.mrx31415.alcova.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.modules.SerializersModule
import okhttp3.Call
import okhttp3.Callback
import okhttp3.CookieJar
import okhttp3.Dispatcher
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.Interceptor
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/** What the server said when something didn't work. `code` is for the app, the message for people. */
class Problem(val status: Int, val code: String, message: String) : IOException(message)

@PublishedApi internal val json = Json { ignoreUnknownKeys = true; encodeDefaults = true; explicitNulls = false
    serializersModule = SerializersModule { polymorphicDefaultDeserializer(Block::class) { Block.Unknown.serializer() }; polymorphicDefaultDeserializer(ScreenBlock::class) { ScreenBlock.Unknown.serializer() } } }

/** One server, as one person. Requests name nobody: the token says who asks. */
class Api(val base: HttpUrl, val token: String?, shared: OkHttpClient = OkHttpClient(), cookies: CookieJar = CookieJar.NO_COOKIES, /** The server no longer knows this device */ private val stranger: () -> Unit = {}) {
    /** Also for pictures. The token goes to this server and nowhere else. */
    val http: OkHttpClient = shared.newBuilder().connectTimeout(8, TimeUnit.SECONDS).cookieJar(cookies).addInterceptor(Interceptor { chain ->
        val r = chain.request()
        val ours = r.url.scheme == base.scheme && r.url.host == base.host && r.url.port == base.port
        chain.proceed(if (!ours) r else r.newBuilder().apply { if (token != null) header("Authorization", "Bearer $token") else header("Origin", origin(base)) }.build())
    }).dispatcher(Dispatcher().apply { maxRequestsPerHost = 12 }).build()

    fun at(path: String): HttpUrl = requireNotNull(base.resolve(path)) { "not an address: $path" }
    /** A cover or photo. It never changes, so it is kept. */
    fun picture(hash: String, width: Int): String = at("/api/v1/pictures/$hash?w=$width").toString()

    /** A long answer takes a while to read, which nothing on the screen should wait for. */
    suspend inline fun <reified T> read(text: String): T = withContext(Dispatchers.Default) { json.decodeFromString(text) }
    suspend inline fun <reified T> get(path: String): T = read(ask("GET", path, null))
    suspend inline fun <reified B, reified T> post(path: String, body: B): T = read(ask("POST", path, json.encodeToString(body)))

    /** Where the answer says nothing. */
    suspend inline fun <reified B> nothing(path: String, body: B) { ask("POST", path, json.encodeToString(body)) }

    @PublishedApi internal suspend fun ask(method: String, path: String, body: String?): String {
        val call = http.newCall(Request.Builder().url(at("/api/v1$path")).method(method, body?.toRequestBody("application/json".toMediaType()) ?: if (method == "POST" || method == "PUT") ByteArray(0).toRequestBody() else null).build())
        return withContext(Dispatchers.IO) {
            call.wait().use { r ->
                val text = r.body.string()
                if (r.isSuccessful) return@use text
                val e = runCatching { json.decodeFromString<ProblemBody>(text).error }.getOrNull()
                if (e?.code == "sign_in" && token != null) stranger()
                throw Problem(r.code, e?.code ?: "unknown", e?.message ?: "The server answered ${r.code}")
            }
        }
    }
    /** A picture that is made when asked for. */
    suspend fun bytes(path: String): ByteArray {
        val call = http.newCall(Request.Builder().url(at("/api/v1$path")).build())
        return withContext(Dispatchers.IO) { call.wait().use { r -> if (r.isSuccessful) r.body.bytes() else throw Problem(r.code, "unknown", "The server answered ${r.code}") } }
    }
    suspend inline fun <reified B, reified T> put(path: String, body: B): T = read(ask("PUT", path, json.encodeToString(body)))
    suspend fun delete(path: String) { ask("DELETE", path, null) }
    /** Changes something, where the answer says nothing. */
    suspend inline fun <reified B> change(path: String, body: B) { ask("PUT", path, json.encodeToString(body)) }
    /** Stars and hearts. `kind` is scene or performer. Null takes the rating away. */
    suspend fun rate(kind: String, id: Long, rating: Int?) { val at = "/me/ratings/$kind/$id"; if (rating == null) delete(at) else ask("PUT", at, json.encodeToString(Rated(rating))) }
    suspend fun like(kind: String, id: Long, on: Boolean) { ask(if (on) "PUT" else "DELETE", "/me/favorites/$kind/$id", null) }
    /** Puts this device in a mood until the next morning, or in none. */
    suspend fun mood(id: Long?) { ask("PUT", "/me/mood", json.encodeToString(InMood(id, id?.let { morning() }))) }
    suspend fun signOut() { ask("DELETE", "/sessions/current", null) }

    companion object {
        fun origin(u: HttpUrl) = u.newBuilder().encodedPath("/").query(null).build().toString().removeSuffix("/")
        /** What someone types as an address: often without http, and without the port Alcova normally has. */
        fun address(typed: String): HttpUrl? {
            val t = typed.trim().trimEnd('/')
            if (t.isEmpty() || t.any(Char::isWhitespace)) return null
            val whole = "://" in t
            val u = (if (whole) t else "http://$t").toHttpUrlOrNull() ?: return null
            val port = Regex(""":\d+$""").containsMatchIn(t.substringAfter("://").substringBefore('/'))
            return u.newBuilder().encodedPath("/").query(null).fragment(null).apply { if (!whole && !port) port(8600) }.build()
        }
    }
}

internal suspend fun Call.wait(): Response = suspendCancellableCoroutine { c ->
    c.invokeOnCancellation { cancel() }
    enqueue(object : Callback {
        override fun onFailure(call: Call, e: IOException) { if (c.isActive) c.resumeWithException(e) }
        override fun onResponse(call: Call, response: Response) { if (c.isActive) c.resume(response) else response.close() }
    })
}
