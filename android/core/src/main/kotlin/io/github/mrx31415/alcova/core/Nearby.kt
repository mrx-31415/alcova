package io.github.mrx31415.alcova.core

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import java.net.Inet4Address
import java.net.InetSocketAddress
import java.net.NetworkInterface
import java.net.Socket
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume

/** A server at home. The name is the computer's, if it told. */
data class Found(val at: HttpUrl, val name: String?)

/** Finds Alcova at home, so nobody has to type an address. */
object Nearby {
    /** The servers that tell the network they are here, whatever their port: see server/src/announce.rs. It goes on listening. */
    fun announced(context: Context): Flow<Found> = channelFlow {
        val nsd = context.getSystemService(NsdManager::class.java) ?: return@channelFlow
        val heard = Channel<NsdServiceInfo>(Channel.UNLIMITED)
        val listener = object : NsdManager.DiscoveryListener {
            override fun onServiceFound(s: NsdServiceInfo) { heard.trySend(s) }
            override fun onServiceLost(s: NsdServiceInfo) {}
            override fun onDiscoveryStarted(type: String) {}
            override fun onDiscoveryStopped(type: String) {}
            override fun onStartDiscoveryFailed(type: String, code: Int) { heard.close() }
            override fun onStopDiscoveryFailed(type: String, code: Int) {}
        }
        nsd.discoverServices("_alcova._tcp", NsdManager.PROTOCOL_DNS_SD, listener)
        try {
            // One after another, as older versions of Android can't look up two at once.
            for (s in heard) nsd.address(s)?.let { (host, port) -> answers(host, port)?.let { send(Found(it, s.serviceName)) } }
        } finally { runCatching { nsd.stopServiceDiscovery(listener) } }
    }

    @Suppress("DEPRECATION") // What replaces it needs Android 14.
    private suspend fun NsdManager.address(s: NsdServiceInfo): Pair<String, Int>? = suspendCancellableCoroutine { c ->
        resolveService(s, object : NsdManager.ResolveListener {
            override fun onServiceResolved(r: NsdServiceInfo) { if (c.isActive) c.resume((r.host as? Inet4Address)?.hostAddress?.let { it to r.port }) }
            override fun onResolveFailed(r: NsdServiceInfo, code: Int) { if (c.isActive) c.resume(null) }
        })
    }

    /** Those that can't tell, as in a Docker container with a network of its own: it asks what is around on Alcova's usual port. */
    suspend fun asked(around: List<String>? = null, port: Int = 8600, found: suspend (Found) -> Unit) = coroutineScope {
        val few = Dispatchers.IO.limitedParallelism(64)
        for (host in around ?: around()) launch(few) { answers(host, port)?.let { found(Found(it, null)) } }
    }

    private val http = OkHttpClient.Builder().followRedirects(false).callTimeout(4, TimeUnit.SECONDS).build()
    /** Its address if Alcova is really there. */
    private suspend fun answers(host: String, port: Int): HttpUrl? = withContext(Dispatchers.IO) {
        // First whether anything is there at all, which is quick to know.
        if (runCatching { Socket().use { it.connect(InetSocketAddress(host, port), 700) } }.isFailure) return@withContext null
        val u = Api.address("$host:$port") ?: return@withContext null
        try { Api(u, null, http).get<Status>("/status"); u } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
    }

    /** The addresses next to this device's own ones. */
    private suspend fun around(): List<String> = withContext(Dispatchers.IO) {
        runCatching { NetworkInterface.getNetworkInterfaces().toList() }.getOrDefault(emptyList())
            .filter { runCatching { it.isUp && !it.isLoopback && !it.isPointToPoint }.getOrDefault(false) }
            .flatMap { it.inetAddresses.toList() }.filter { it is Inet4Address && it.isSiteLocalAddress }
            .flatMap { next(it.hostAddress.orEmpty()) }.distinct()
    }
    /** A home network is rarely larger than this, and in a larger one it would take too long. */
    internal fun next(own: String): List<String> = own.substringBeforeLast('.').let { net -> (1..254).map { "$net.$it" } } - own
}
