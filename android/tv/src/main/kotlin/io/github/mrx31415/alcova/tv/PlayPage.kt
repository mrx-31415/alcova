package io.github.mrx31415.alcova.tv

import android.view.SurfaceView
import androidx.activity.compose.BackHandler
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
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
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.tv.material3.Text
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Moment
import io.github.mrx31415.alcova.core.Scene
import io.github.mrx31415.alcova.core.SceneTime
import io.github.mrx31415.alcova.core.Track
import io.github.mrx31415.alcova.core.Tracks
import io.github.mrx31415.alcova.core.step
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.MomentPicture
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.Strip
import io.github.mrx31415.alcova.shared.Tight
import io.github.mrx31415.alcova.shared.Tile
import io.github.mrx31415.alcova.shared.rememberPlaying
import io.github.mrx31415.alcova.shared.rememberTracks
import io.github.mrx31415.alcova.shared.sheet
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first

@Composable fun PlayPage(a: Alcova, api: Api, page: Page.Play, may: () -> Boolean, leave: () -> Unit) {
    val v = rememberPlaying(api, page, may, leave); val scene = v.scene; val moments = remember(scene) { v.moments }; val sheet = sheet(api, scene?.sprites)
    val position = v.position; val length = v.length; val playing = v.playing
    var shown by remember { mutableStateOf(true) }; var touched by remember { mutableIntStateOf(0) }
    /** Which moment is chosen, while they are shown. */
    var pick by remember { mutableStateOf<Int?>(null) }
    val me = remember { FocusRequester() }
    /** What a plugin saw, and which row and stretch of it is chosen while it is shown. */
    val tracks = rememberTracks(a, api, v.id, false); val rows = remember(tracks) { tracks?.seen.orEmpty() }
    var lane by remember { mutableStateOf<Int?>(null) }; var block by remember { mutableIntStateOf(0) }
    LaunchedEffect(page.returning) { me.requestFocus() }
    val menus = LocalMenus.current
    fun more() { offered(a, "player", "${scene?.title ?: ""}  ·  ${time(v.at)}") { SceneTime.of(v.id, v.at) }?.let { v.player.pause(); menus.open = it } }
    LaunchedEffect(touched, playing) { shown = true; if (playing) { delay(3500); shown = false } }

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
                else -> if (first) here.starts.getOrNull(block)?.let { v.go(it); lane = null }
            }
        }) else if (p != null && e.key in listOf(Key.DirectionLeft, Key.DirectionRight, Key.DirectionUp, Key.DirectionDown, Key.DirectionCenter, Key.Enter, Key.NumPadEnter)) ({
            when (e.key) {
                Key.DirectionLeft -> pick = (p - 1).coerceAtLeast(0)
                Key.DirectionRight -> pick = (p + 1).coerceAtMost(moments.lastIndex)
                Key.DirectionUp, Key.DirectionDown -> pick = null
                else -> if (first) { v.go(moments[p].seconds); pick = null }
            }
        }) else when (e.key) {
            Key.DirectionCenter, Key.Enter, Key.NumPadEnter, Key.Spacebar, Key.MediaPlayPause -> ({ if (first) v.toggle() else if (e.nativeKeyEvent.repeatCount == 1 && e.key in OK) more() })
            Key.MediaPlay -> ({ v.player.play() }); Key.MediaPause -> ({ v.player.pause() }); Key.MediaStop -> leave
            Key.DirectionLeft -> ({ v.move(-far) }); Key.DirectionRight -> ({ v.move(far) })
            Key.MediaRewind -> ({ v.move(-30.0) }); Key.MediaFastForward -> ({ v.move(30.0) })
            Key.MediaPrevious -> ({ v.moment(false) }); Key.MediaNext -> ({ v.moment(true) })
            Key.DirectionUp -> ({ if (moments.isNotEmpty()) pick = moments.indexOfLast { it.seconds <= position + .5 }.coerceAtLeast(0) })
            Key.DirectionDown -> ({ if (rows.isNotEmpty() && length > 0) row(rows.indexOfFirst { it.on(position) }.coerceAtLeast(0)) })
            else -> null
        }
        if (act != null && e.type == KeyEventType.KeyDown) { touched++; act() }
        act != null
    }.focusable().testTag("player")) {
        AndroidView({ SurfaceView(it).also(v.player::setVideoSurfaceView) }, Modifier.align(Alignment.Center).aspectRatio(v.ratio, v.ratio < 16f / 9))
        if (shown || v.aim != null || v.problem != null || pick != null || lane != null) Controls(api, scene, moments, pick, tracks, rows, lane, block, v.at, length, playing, v.busy, v.problem, sheet.takeIf { v.jumping }, holding(a.me, "player"))
    }
}

@Composable private fun Controls(api: Api, s: Scene?, moments: List<Moment>, pick: Int?, tracks: Tracks?, rows: List<Track>, lane: Int?, block: Int, at: Double, length: Double, playing: Boolean, busy: Boolean, problem: String?, sheet: ImageBitmap?, hold: String?) = Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to Color(0x99000000), .3f to Color.Transparent, .6f to Color.Transparent, 1f to Color(0xcc000000)))) {
    Text(s?.title ?: "", Modifier.padding(Edge), color = Color.White, style = Tight, fontSize = 30.sp, maxLines = 1)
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
            val hint = if (pick != null || lane != null) "OK goes there" else listOfNotNull("↑ Moments".takeIf { moments.isNotEmpty() }, "↓ What happens".takeIf { rows.isNotEmpty() }, hold).joinToString("   ")
            if (hint.isNotEmpty()) Text(hint, color = Color(0xffc8d3ea), fontSize = 14.sp)
        }
    }
}
