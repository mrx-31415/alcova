package io.github.mrx31415.alcova.core

import android.media.MediaCodecList
import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.source.ProgressiveMediaSource
import androidx.media3.extractor.Extractor
import androidx.media3.extractor.ExtractorOutput
import androidx.media3.extractor.ExtractorsFactory
import androidx.media3.extractor.SeekMap
import androidx.media3.extractor.SeekPoint
import androidx.media3.extractor.mp4.FragmentedMp4Extractor
import java.io.IOException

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

/** The short clips that were made of these scenes. */
@OptIn(UnstableApi::class)
fun previews(api: Api, scenes: List<Card>): List<MediaSource> { val f = ProgressiveMediaSource.Factory(OkHttpDataSource.Factory(api.http)); return scenes.map { f.createMediaSource(MediaItem.fromUri(api.at("/api/v1/scenes/${it.id}/preview").toString())) } }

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
