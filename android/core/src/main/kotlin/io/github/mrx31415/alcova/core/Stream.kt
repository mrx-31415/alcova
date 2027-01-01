package io.github.mrx31415.alcova.core

import android.content.Context
import android.media.MediaCodecList
import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.cache.Cache
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.CacheWriter
import androidx.media3.datasource.cache.LeastRecentlyUsedCacheEvictor
import androidx.media3.datasource.cache.SimpleCache
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.source.ProgressiveMediaSource
import androidx.media3.extractor.Extractor
import androidx.media3.extractor.ExtractorOutput
import androidx.media3.extractor.ExtractorsFactory
import androidx.media3.extractor.SeekMap
import androidx.media3.extractor.SeekPoint
import androidx.media3.extractor.mp4.FragmentedMp4Extractor
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.runInterruptible
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext

/** What this device decodes beyond H.264 and AAC, asked of the device itself. */
fun can(): Can {
    val types = MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.filterNot { it.isEncoder }.flatMap { it.supportedTypes.toList() }.map { it.lowercase() }.toSet()
    return Can(hevc = "video/hevc" in types, ac3 = "audio/ac3" in types && "audio/eac3" in types)
}

/** Plays what the server answered. A file goes as it is. What is converted begins wherever it is asked to, so it can be jumped in like a file. */
@OptIn(UnstableApi::class)
fun source(api: Api, p: Playback): MediaSource {
    val http = OkHttpDataSource.Factory(api.http)
    val item = MediaItem.fromUri(api.at(p.url).toString())
    if (p.how == "direct") return ProgressiveMediaSource.Factory(http).createMediaSource(item)
    val length = p.duration?.let { (it * C.MICROS_PER_SECOND).toLong() } ?: C.TIME_UNSET
    return ProgressiveMediaSource.Factory({ FromSecond(http.createDataSource()) }, ExtractorsFactory { arrayOf<Extractor>(Pieces(length)) }).createMediaSource(item)
}

/** Short clips, by their addresses on the server. */
@OptIn(UnstableApi::class)
fun films(api: Api, paths: List<String>): List<MediaSource> { val f = ProgressiveMediaSource.Factory(Soon.from(api)); return paths.map { f.createMediaSource(MediaItem.fromUri(api.at(it).toString())) } }

/** Short clips that are probably shown next. They are kept until the app starts again, as the server may make new ones. */
@OptIn(UnstableApi::class)
object Soon {
    private const val MOST = 200L * 1024 * 1024
    @Volatile private var kept: Cache? = null
    internal fun from(api: Api): DataSource.Factory { val http = OkHttpDataSource.Factory(api.http); val c = kept ?: return http; return CacheDataSource.Factory().setCache(c).setUpstreamDataSourceFactory(http).setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR) }
    @Synchronized private fun open(context: Context) { if (kept != null) return; val dir = File(context.cacheDir, "clips"); val list = StandaloneDatabaseProvider(context.applicationContext); SimpleCache.delete(dir, list); kept = SimpleCache(dir, LeastRecentlyUsedCacheEvictor(MOST), list) }
    /** Two at a time, the first ones first. Stops when nobody waits for it any more. One that can't be had is asked for again when it is shown. */
    suspend fun fetch(context: Context, api: Api, paths: List<String>) = withContext(Dispatchers.IO) {
        open(context); val from = from(api) as? CacheDataSource.Factory ?: return@withContext; val two = Semaphore(2)
        for (p in paths.distinct()) launch { two.withPermit { try { runInterruptible { CacheWriter(from.createDataSource(), DataSpec(Uri.parse(api.at(p).toString())), null, null).cache() } } catch (_: IOException) {} } }
    }
}

/** ExoPlayer asks for places in a file by byte. The bytes of a stream that is made on the way aren't known, so the upper half of
 *  that number is the time instead, in milliseconds, and the lower half what was read from there. */
internal object Place {
    fun of(us: Long): Long = us.coerceAtLeast(0) / 1000 shl 32
    fun millis(position: Long): Long = position ushr 32
    fun read(position: Long): Long = position and 0xffffffffL
}

@OptIn(UnstableApi::class)
private class FromSecond(private val http: DataSource) : DataSource by http {
    override fun open(spec: DataSpec): Long {
        // The same bytes don't come twice. The player starts again from where it is.
        if (Place.read(spec.position) != 0L) throw IOException("The connection was lost")
        val at = Uri.parse("${spec.uri}?start=${Place.millis(spec.position) / 1000.0}")
        http.open(spec.buildUpon().setUri(at).setPosition(0).setLength(C.LENGTH_UNSET.toLong()).build())
        return C.LENGTH_UNSET.toLong()
    }
}

/** The pieces carry their time in the video. Only that one can jump in them isn't written there. */
@OptIn(UnstableApi::class)
private class Pieces(private val length: Long, private val mp4: FragmentedMp4Extractor = FragmentedMp4Extractor()) : Extractor by mp4 {
    override fun init(output: ExtractorOutput) = mp4.init(object : ExtractorOutput by output {
        override fun seekMap(seekMap: SeekMap) = output.seekMap(object : SeekMap {
            override fun isSeekable() = true
            override fun getDurationUs() = length
            override fun getSeekPoints(timeUs: Long) = SeekMap.SeekPoints(SeekPoint(timeUs, Place.of(timeUs)))
        })
    })
}
