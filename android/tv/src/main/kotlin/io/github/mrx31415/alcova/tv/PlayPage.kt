package io.github.mrx31415.alcova.tv

import android.view.SurfaceView
import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.annotation.OptIn
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.media3.common.C
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.tv.material3.Text
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Can
import io.github.mrx31415.alcova.core.Counted
import io.github.mrx31415.alcova.core.Moment
import io.github.mrx31415.alcova.core.Playback
import io.github.mrx31415.alcova.core.Problem
import io.github.mrx31415.alcova.core.Scene
import io.github.mrx31415.alcova.core.Track
import io.github.mrx31415.alcova.core.Tracks
import io.github.mrx31415.alcova.core.Watched
import io.github.mrx31415.alcova.core.Watching
import io.github.mrx31415.alcova.core.can
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.core.source
import io.github.mrx31415.alcova.core.step
import io.github.mrx31415.alcova.core.time
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Outlives the page: the last report is sent while it closes. */
private val reports = CoroutineScope(SupervisorJob() + Dispatchers.IO)

@OptIn(UnstableApi::class)
@Composable fun PlayPage(a: Alcova, api: Api, page: Page.Play, may: () -> Boolean, leave: () -> Unit) {
    val life = LocalLifecycleOwner.current.lifecycle
    val id = page.id; val from = remember { page.at }
    val context = LocalContext.current; val scope = rememberCoroutineScope()
    val player = remember { ExoPlayer.Builder(context)
        // The server is at home: half a second is enough to begin, and a minute ahead carries over a hitch.
        .setLoadControl(DefaultLoadControl.Builder().setBufferDurationsMs(20_000, 60_000, 500, 1500).build()).build() }
    var scene by remember { mutableStateOf<Scene?>(null) }
    var watching by remember { mutableStateOf<Watching?>(null) }
    var length by remember { mutableDoubleStateOf(0.0) }
    var position by remember { mutableDoubleStateOf(from) }
    /** Where left and right have gone to, until the video follows. */
    var aim by remember { mutableStateOf<Double?>(null) }
    /** From the first press until the video is there: the small picture shows where it goes. */
    var jumping by remember { mutableStateOf(false) }
    var playing by remember { mutableStateOf(false) }; var busy by remember { mutableStateOf(true) }
    var problem by remember { mutableStateOf<String?>(null) }
    var ratio by remember { mutableFloatStateOf(16f / 9) }
    var shown by remember { mutableStateOf(true) }; var touched by remember { mutableIntStateOf(0) }
    /** Which moment is chosen, while they are shown. */
    var pick by remember { mutableStateOf<Int?>(null) }
    val moments = remember(scene) { scene?.moments.orEmpty().sortedBy { it.seconds } }
    val sheet = sheet(api, scene?.sprites)
    /** What a plugin saw, and which row and stretch of it is chosen while it is shown. */
    val tracks = rememberTracks(a, api, id, false); val rows = remember(tracks) { tracks?.seen.orEmpty() }
    var lane by remember { mutableStateOf<Int?>(null) }; var block by remember { mutableIntStateOf(0) }
    val me = remember { FocusRequester() }

    fun tell(w: Watched?) { if (w != null) reports.launch { runCatching { api.post<Watched, Counted>("/me/plays", w) } } }
    /** How it may be asked for: first the file itself, then in pieces, then only what everything can play. */
    val ways = remember { can().let { listOf(it, it.copy(direct = false), Can(hevc = false, ac3 = false, direct = false)) } }
    var way by remember { mutableIntStateOf(0) }; var lost by remember { mutableIntStateOf(0) }
    suspend fun start(at: Double) {
        val p: Playback = api.post("/scenes/$id/playback", ways[way])
        p.duration?.let { length = it }
        player.setMediaSource(source(api, p), (at * 1000).toLong()); player.prepare()
        // Getting here took a moment. Someone who left meanwhile, or is asked for the code, mustn't hear it begin.
        player.playWhenReady = life.currentState.isAtLeast(Lifecycle.State.STARTED) && may()
    }
    fun begin(at: Double) { problem = null; scope.launch {
        while (true) try { start(at); return@launch } catch (e: CancellationException) { throw e } catch (e: Exception) {
            // A server that starts again is back in a moment.
            if (e is Problem || e !is IOException || lost >= 3) { problem = say(e); return@launch }
            lost++; delay(1500L * lost)
        }
    } }
    LaunchedEffect(Unit) {
        me.requestFocus(); begin(from)
        try {
            val s: Scene = api.get("/scenes/$id"); scene = s; watching = Watching(id, if (from > 0) 0.0 else s.my.resumeAt); s.duration?.let { if (length == 0.0) length = it }
        } catch (e: CancellationException) { throw e } catch (_: Exception) { /* It plays without a title too. */ }
    }
    val window = LocalActivity.current?.window
    DisposableEffect(Unit) {
        val l = object : Player.Listener {
            override fun onIsPlayingChanged(isPlaying: Boolean) {
                playing = isPlaying; touched++
                if (isPlaying) { lost = 0; window?.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) } else { window?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON); if (!player.playWhenReady) tell(watching?.report(player.currentPosition / 1000.0)) }
            }
            override fun onPlaybackStateChanged(state: Int) { busy = state == Player.STATE_BUFFERING; if (state == Player.STATE_READY && aim == null) jumping = false; if (state == Player.STATE_ENDED) { tell(watching?.report(length)); leave() } }
            override fun onVideoSizeChanged(size: VideoSize) { if (size.height > 0) ratio = size.width * size.pixelWidthHeightRatio / size.height }
            override fun onPlayerError(e: PlaybackException) {
                val at = player.currentPosition / 1000.0; busy = false
                val network = e.errorCode in 2000..2999
                if (network && lost < 3) { lost++; scope.launch { delay(700L * lost); begin(at) } }
                else if (!network && way < ways.lastIndex) { way++; begin(at) }
                else problem = if (network) "The connection was lost" else "This video can't be played here"
            }
        }
        player.addListener(l)
        onDispose { tell(watching?.report(player.currentPosition / 1000.0)); window?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON); player.release() }
    }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { player.pause() }
    LaunchedEffect(Unit) { while (true) { if (aim == null) { position = player.currentPosition / 1000.0; if (player.playbackState == Player.STATE_READY) page.at = position }; if (player.duration != C.TIME_UNSET && player.duration > 0) length = player.duration / 1000.0; tell(watching?.tick(android.os.SystemClock.elapsedRealtime(), player.isPlaying, position)); delay(250) } }
    // The video follows once the button rests, so a long way is one jump.
    LaunchedEffect(aim) { val t = aim ?: return@LaunchedEffect; delay(350); player.seekTo((t * 1000).toLong()); position = t; aim = null }
    LaunchedEffect(touched, playing) { shown = true; if (playing) { delay(3500); shown = false } }

    fun move(by: Double) { if (length > 0) { jumping = true; aim = ((aim ?: position) + by).coerceIn(0.0, (length - 1).coerceAtLeast(0.0)) } }
    fun toggle() { if (problem != null) { way = 0; lost = 0; begin(position) } else if (player.playWhenReady) player.pause() else player.play() }
    fun moment(next: Boolean) { val t = aim ?: position; moments.let { l -> if (next) l.firstOrNull { it.seconds > t + 1 } else l.lastOrNull { it.seconds < t - 3 } }?.let { jumping = true; aim = it.seconds } }
    fun row(i: Int) { lane = i; block = rows[i].at(position) }
    BackHandler { if (lane != null) lane = null else if (pick != null) pick = null else if (shown && playing) shown = false else leave() }
    Box(Modifier.fillMaxSize().background(Color.Black).focusRequester(me).onKeyEvent { e ->
        val far = step(e.nativeKeyEvent.repeatCount).toDouble(); val first = e.nativeKeyEvent.repeatCount == 0
        val p = pick
        val here = lane?.let(rows::getOrNull)
        val act: (() -> Unit)? = if (here != null && e.key in listOf(Key.DirectionLeft, Key.DirectionRight, Key.DirectionUp, Key.DirectionDown, Key.DirectionCenter, Key.Enter, Key.NumPadEnter)) ({
            when (e.key) {
                Key.DirectionLeft -> block = (block - 1).coerceAtLeast(0)
                Key.DirectionRight -> block = (block + 1).coerceAtMost((here.starts.size - 1).coerceAtLeast(0))
                Key.DirectionUp -> if (lane == 0) lane = null else row(lane!! - 1)
                Key.DirectionDown -> if (lane!! < rows.lastIndex) row(lane!! + 1)
                else -> if (first) here.starts.getOrNull(block)?.let { jumping = true; aim = it; lane = null; player.play() }
            }
        }) else if (p != null && e.key in listOf(Key.DirectionLeft, Key.DirectionRight, Key.DirectionUp, Key.DirectionDown, Key.DirectionCenter, Key.Enter, Key.NumPadEnter)) ({
            when (e.key) {
                Key.DirectionLeft -> pick = (p - 1).coerceAtLeast(0)
                Key.DirectionRight -> pick = (p + 1).coerceAtMost(moments.lastIndex)
                Key.DirectionUp, Key.DirectionDown -> pick = null
                else -> if (first) { jumping = true; aim = moments[p].seconds; pick = null; player.play() }
            }
        }) else when (e.key) {
            Key.DirectionCenter, Key.Enter, Key.NumPadEnter, Key.Spacebar, Key.MediaPlayPause -> ({ if (first) toggle() })
            Key.MediaPlay -> ({ player.play() }); Key.MediaPause -> ({ player.pause() }); Key.MediaStop -> leave
            Key.DirectionLeft -> ({ move(-far) }); Key.DirectionRight -> ({ move(far) })
            Key.MediaRewind -> ({ move(-30.0) }); Key.MediaFastForward -> ({ move(30.0) })
            Key.MediaPrevious -> ({ moment(false) }); Key.MediaNext -> ({ moment(true) })
            Key.DirectionUp -> ({ if (moments.isNotEmpty()) pick = moments.indexOfLast { it.seconds <= position + .5 }.coerceAtLeast(0) })
            Key.DirectionDown -> ({ if (rows.isNotEmpty() && length > 0) row(rows.indexOfFirst { it.on(position) }.coerceAtLeast(0)) })
            else -> null
        }
        if (act != null && e.type == KeyEventType.KeyDown) { touched++; act() }
        act != null
    }.focusable().testTag("player")) {
        AndroidView({ SurfaceView(it).also(player::setVideoSurfaceView) }, Modifier.align(Alignment.Center).aspectRatio(ratio, ratio < 16f / 9))
        if (shown || aim != null || problem != null || pick != null || lane != null) Controls(api, scene, moments, pick, tracks, rows, lane, block, aim ?: position, length, playing, busy, problem, sheet.takeIf { jumping })
    }
}

@Composable private fun Controls(api: Api, s: Scene?, moments: List<Moment>, pick: Int?, tracks: Tracks?, rows: List<Track>, lane: Int?, block: Int, at: Double, length: Double, playing: Boolean, busy: Boolean, problem: String?, sheet: ImageBitmap?) = Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to Color(0x99000000), .3f to Color.Transparent, .6f to Color.Transparent, 1f to Color(0xcc000000)))) {
    Text(s?.title ?: "", Modifier.padding(Edge), color = Color.White, fontSize = 24.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
    val word = problem?.let { "$it. Press OK to try again" } ?: if (busy) "Loading…" else if (!playing && lane == null) "Paused" else null
    if (word != null) Text(word, Modifier.align(Alignment.Center).clip(Round).background(Color(0xb3000000)).padding(horizontal = 22.dp, vertical = 12.dp), color = if (problem != null) Ink.playBad else Color.White, fontSize = 18.sp)
    Column(Modifier.align(Alignment.BottomStart).padding(Edge), Arrangement.spacedBy(12.dp)) {
        if (pick != null) {
            val list = rememberLazyListState(pick)
            LaunchedEffect(pick) { list.animateScrollToItem((pick - 1).coerceAtLeast(0)) }
            LazyRow(Modifier.testTag("moments"), list, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                itemsIndexed(moments, { _, m -> m.id }) { i, m ->
                    Column(Modifier.width(190.dp).alpha(if (i == pick) 1f else .65f)) {
                        Box(Modifier.fillMaxWidth().aspectRatio(16f / 9).clip(Round).background(Ink.playPanel).border(3.dp, if (i == pick) Ink.playMoment else Color.Transparent, Round)) { MomentPicture(api, m.id, s?.sprites, if (length > 0) (m.seconds / length).toFloat() else 0f) }
                        Text(m.title, Modifier.padding(top = 6.dp), color = Color.White, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(time(m.seconds), color = Color(0xffc8d3ea), fontSize = 13.sp)
                    }
                }
            }
        }
        if (lane != null) {
            val list = rememberLazyListState((lane - 2).coerceAtLeast(0))
            LaunchedEffect(lane) { list.animateScrollToItem((lane - 2).coerceAtLeast(0)) }
            LazyColumn(Modifier.fillMaxWidth().heightIn(max = 236.dp).clip(Round).background(Color(0xc0000000)).padding(horizontal = 16.dp).testTag("lanes"), list, contentPadding = PaddingValues(vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                itemsIndexed(rows, { _, r -> r.label }) { i, r -> Lane(r, length, Color.White, Color(0x55ffffff), Ink.playAccent, Modifier.alpha(if (i == lane) 1f else .6f), at, if (i == lane) block else null) }
            }
        }
        val part = if (length > 0) (at / length).toFloat().coerceIn(0f, 1f) else 0f
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val wide = maxWidth
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (sheet != null && pick == null && lane == null) {
                    val show = 220.dp
                    Tile(sheet, part, Modifier.offset(x = (wide * part - show / 2).coerceIn(0.dp, wide - show)).width(show).aspectRatio(sheet.width.toFloat() / sheet.height).clip(Round).testTag("frame"))
                }
                Box(Modifier.fillMaxWidth().height(16.dp), Alignment.CenterStart) {
                    Box(Modifier.fillMaxWidth().height(5.dp).clip(CircleShape).background(Color(0x55ffffff)))
                    Box(Modifier.fillMaxWidth(part).height(5.dp).clip(CircleShape).background(Ink.playAccent))
                    if (length > 0) s?.moments?.forEach { Box(Modifier.offset(x = wide * (it.seconds / length).toFloat().coerceIn(0f, 1f)).width(3.dp).height(12.dp).background(Ink.playMoment)) }
                    Box(Modifier.offset(x = wide * part - 8.dp).size(16.dp).clip(CircleShape).background(Color.White))
                }
                if (tracks != null && length > 0) Strip(tracks, length, empty = Color(0x33ffffff), other = Ink.playAccent)
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Text("${time(at)} / ${time(length)}", Modifier.testTag("time"), color = Color.White, fontSize = 16.sp)
            s?.moments?.filter { it.seconds <= at + .5 }?.maxByOrNull { it.seconds }?.let { Text(it.title, color = Ink.playMoment, fontSize = 16.sp) }
            val hint = if (pick != null || lane != null) "OK goes there" else listOfNotNull("↑ Moments".takeIf { moments.isNotEmpty() }, "↓ What happens".takeIf { rows.isNotEmpty() }).joinToString("   ")
            if (hint.isNotEmpty()) Text(hint, color = Color(0xffc8d3ea), fontSize = 14.sp)
        }
    }
}
