package io.github.mrx31415.alcova.shared

import android.content.Context
import android.view.WindowManager
import androidx.activity.compose.LocalActivity
import androidx.annotation.OptIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Can
import io.github.mrx31415.alcova.core.Counted
import io.github.mrx31415.alcova.core.Playback
import io.github.mrx31415.alcova.core.Problem
import io.github.mrx31415.alcova.core.Scene
import io.github.mrx31415.alcova.core.Watched
import io.github.mrx31415.alcova.core.Watching
import io.github.mrx31415.alcova.core.can
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.core.source
import java.io.IOException
import kotlin.math.abs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

/** Outlives the page: the last report is sent while it closes. */
private val reports = CoroutineScope(SupervisorJob() + Dispatchers.IO)
@Volatile private var telling: Job? = null
/** Waits until the server knows where the last video was left, or what is asked next would still have the old place. */
suspend fun told() { withTimeoutOrNull(1500) { telling?.join() } }

/** One video while its page is open: getting it to play in whichever way works, jumping in it, and telling the server what was watched. */
@OptIn(UnstableApi::class)
class Playing internal constructor(context: Context, private val api: Api, private val page: Page.Play, private val scope: CoroutineScope, private val may: () -> Boolean) {
    val id = page.id
    val player = ExoPlayer.Builder(context)
        // The server is at home: half a second is enough to begin, and a minute ahead carries over a hitch.
        .setLoadControl(DefaultLoadControl.Builder().setBufferDurationsMs(20_000, 60_000, 500, 1500).build())
        // Other sound stops while it plays, and it stops for a call or when headphones are pulled out.
        .setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(), true).setHandleAudioBecomingNoisy(true).build()
    /** The frame where a finger is, over the video until that is there too. */
    val frames = Frames(api, id, scope)
    /** A finger holds it somewhere. */
    var held by mutableStateOf(false); private set
    var scene by mutableStateOf<Scene?>(null); private set
    var length by mutableDoubleStateOf(0.0); private set
    var position by mutableDoubleStateOf(page.at); private set
    /** Where someone has gone to, until the video follows. */
    var aim by mutableStateOf<Double?>(null); private set
    /** From the first press until the video is there: the small picture shows where it goes. */
    var jumping by mutableStateOf(false); private set
    var playing by mutableStateOf(false); private set
    var busy by mutableStateOf(true); private set
    var problem by mutableStateOf<String?>(null); private set
    var ratio by mutableFloatStateOf(16f / 9); private set
    val moments get() = scene?.moments.orEmpty().sortedBy { it.seconds }
    /** Where it is, or will be in a moment. */
    val at get() = aim ?: position

    private var watching: Watching? = null
    private fun tell(w: Watched?) { if (w != null) telling = reports.launch { runCatching { api.post<Watched, Counted>("/me/plays", w) } } }
    /** How it may be asked for: first the file itself, then in pieces, then only what everything can play. */
    private val ways = can().let { listOf(it, it.copy(direct = false), Can(hevc = false, ac3 = false, direct = false)) }
    private var way = 0; private var lost = 0
    private suspend fun start(at: Double) {
        val p: Playback = api.post("/scenes/$id/playback", ways[way])
        p.duration?.let { length = it }
        player.setMediaSource(source(api, p), (at * 1000).toLong()); player.prepare()
        // Getting here took a moment. Someone who left meanwhile, or is asked for the code, mustn't hear it begin.
        player.playWhenReady = may()
    }
    private fun begin(at: Double) { problem = null; scope.launch {
        while (true) try { start(at); return@launch } catch (e: CancellationException) { throw e } catch (e: Exception) {
            // A server that starts again is back in a moment.
            if (e is Problem || e !is IOException || lost >= 3) { problem = say(e); return@launch }
            lost++; delay(1500L * lost)
        }
    } }
    internal suspend fun open() {
        val from = page.at; begin(from)
        try {
            val s: Scene = api.get("/scenes/$id"); scene = s; watching = Watching(id, if (from > 0) 0.0 else s.my.resumeAt); s.duration?.let { if (length == 0.0) length = it }
        } catch (e: CancellationException) { throw e } catch (_: Exception) { /* It plays without a title too. */ }
    }
    internal fun listener(awake: (Boolean) -> Unit, ended: () -> Unit) = object : Player.Listener {
        override fun onIsPlayingChanged(isPlaying: Boolean) {
            playing = isPlaying; awake(isPlaying)
            if (isPlaying) lost = 0 else if (!player.playWhenReady) tell(watching?.report(player.currentPosition / 1000.0))
        }
        override fun onPlaybackStateChanged(state: Int) { busy = state == Player.STATE_BUFFERING; if (state == Player.STATE_READY && aim == null) jumping = false; if (state == Player.STATE_ENDED) { tell(watching?.report(length)); ended() } }
        override fun onRenderedFirstFrame() { if (!held) frames.clear() }
        override fun onVideoSizeChanged(size: VideoSize) { if (size.height > 0) ratio = size.width * size.pixelWidthHeightRatio / size.height }
        override fun onPlayerError(e: PlaybackException) {
            val at = player.currentPosition / 1000.0; busy = false
            val network = e.errorCode in 2000..2999
            if (network && lost < 3) { lost++; scope.launch { delay(700L * lost); begin(at) } }
            else if (!network && way < ways.lastIndex) { way++; begin(at) }
            else problem = if (network) "The connection was lost" else "This video can't be played here"
        }
    }
    /** Out of sight, or closed. */
    internal fun left() { if (player.playbackState != Player.STATE_ENDED) tell(watching?.report(aim ?: (player.currentPosition / 1000.0), true)) }
    internal fun close() { left(); player.release() }
    internal suspend fun follow() { while (true) {
        if (aim == null) { position = player.currentPosition / 1000.0; if (player.playbackState == Player.STATE_READY) page.at = position }
        if (player.duration != C.TIME_UNSET && player.duration > 0) length = player.duration / 1000.0
        tell(watching?.tick(android.os.SystemClock.elapsedRealtime(), player.isPlaying, position)); delay(250)
    } }
    // The video follows once the button or finger rests, so a long way is one jump.
    internal suspend fun jump() { val t = aim ?: return; if (held) return; delay(350); player.seekTo((t * 1000).toLong()); position = t; aim = null }

    fun seek(to: Double) { if (length > 0) { jumping = true; aim = to.coerceIn(0.0, (length - 1).coerceAtLeast(0.0)) } }
    /** A finger is there. The video itself waits until it lets go. */
    fun look(to: Double) { if (length > 0) { val t = to.coerceIn(0.0, (length - 1).coerceAtLeast(0.0)); val small = abs(t - at) < 10; held = true; jumping = true; aim = t; frames.to(t, small) } }
    /** The finger let go: on to there, or back to the video. */
    fun settle(keep: Boolean) {
        val t = aim; held = false; frames.stop(); aim = null
        if (!keep || t == null) { frames.clear(); jumping = false; return }
        player.seekTo((t * 1000).toLong()); position = t; page.at = t
        // Normally the video takes over with its first frame there.
        scope.launch { delay(2500); if (!held) frames.clear() }
    }
    fun move(by: Double) = seek(at + by)
    /** Goes there and plays, also if it was paused. */
    fun go(to: Double) { seek(to); player.play() }
    fun toggle() { if (problem != null) { way = 0; lost = 0; begin(position) } else if (player.playWhenReady) player.pause() else player.play() }
    fun moment(next: Boolean) { val t = at; moments.let { l -> if (next) l.firstOrNull { it.seconds > t + 1 } else l.lastOrNull { it.seconds < t - 3 } }?.let { seek(it.seconds) } }
}

/** `may` says whether it may begin by itself, which it mustn't behind the lock. */
@OptIn(UnstableApi::class)
@Composable fun rememberPlaying(api: Api, page: Page.Play, may: () -> Boolean, ended: () -> Unit): Playing {
    val context = LocalContext.current; val scope = rememberCoroutineScope(); val life = LocalLifecycleOwner.current.lifecycle; val window = LocalActivity.current?.window
    val p = remember { Playing(context, api, page, scope) { life.currentState.isAtLeast(Lifecycle.State.STARTED) && may() } }
    val end by rememberUpdatedState(ended)
    DisposableEffect(p) {
        fun awake(on: Boolean) { if (on) window?.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) else window?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
        p.player.addListener(p.listener(::awake) { end() })
        onDispose { awake(false); p.close() }
    }
    LaunchedEffect(p) { launch { p.open() }; p.follow() }
    LaunchedEffect(p.aim) { p.jump() }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { p.player.pause(); p.left() }
    return p
}
