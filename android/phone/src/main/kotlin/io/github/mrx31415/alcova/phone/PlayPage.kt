package io.github.mrx31415.alcova.phone

import android.content.pm.ActivityInfo
import android.view.SurfaceView
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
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
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Moment
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.MomentPicture
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Playing
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.Strip
import io.github.mrx31415.alcova.shared.Tile
import io.github.mrx31415.alcova.shared.colour
import io.github.mrx31415.alcova.shared.rememberPlaying
import io.github.mrx31415.alcova.shared.rememberTracks
import io.github.mrx31415.alcova.shared.sheet
import kotlinx.coroutines.delay

private enum class Below { Moments, Rows }

/** The video over the whole screen. A tap shows the controls, and two at a side go ten seconds. */
@Composable fun PlayPage(a: Alcova, api: Api, page: Page.Play, leave: () -> Unit) {
    val v = rememberPlaying(api, page, { a.asking == null }, leave); val sheet = sheet(api, v.scene?.sprites); val moments = remember(v.scene) { v.moments }
    val tracks = rememberTracks(a, api, v.id, false); val rows = remember(tracks) { tracks?.seen.orEmpty() }
    var shown by remember { mutableStateOf(true) }; var touched by remember { mutableIntStateOf(0) }; var below by remember { mutableStateOf<Below?>(null) }
    LaunchedEffect(shown, touched, v.playing, v.aim, below) { if (shown && v.playing && v.aim == null && below == null) { delay(3500); shown = false } }
    Whole(v.ratio)
    BackHandler(below != null) { below = null }
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        AndroidView({ SurfaceView(it).also(v.player::setVideoSurfaceView) }, Modifier.align(Alignment.Center).fitting(v.ratio))
        Box(Modifier.fillMaxSize().testTag("player").pointerInput(Unit) { detectTapGestures(onDoubleTap = { v.move(if (it.x < size.width / 2) -10.0 else 10.0); shown = true; touched++ }) { if (below != null) below = null else shown = !shown; touched++ } })
        val word = v.problem?.let { "$it." }
        if (shown || v.aim != null || word != null || v.busy) Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to Color(0x99000000), .3f to Color.Transparent, .6f to Color.Transparent, 1f to Color(0xcc000000))).safeDrawingPadding()) {
            Row(Modifier.align(Alignment.TopStart), verticalAlignment = Alignment.CenterVertically) { Sign(R.drawable.back, "Back", leave, colour = Color.White); Text(v.scene?.title ?: "", color = Color.White, fontSize = 18.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            if (below == null) Column(Modifier.align(Alignment.Center), Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
                if (word != null) { Text(word, color = Ink.playBad); Press("Try again", v::toggle) } else if (v.busy) CircularProgressIndicator(color = Color.White)
                else Sign(if (v.playing) R.drawable.pause else R.drawable.play, if (v.playing) "Pause" else "Play", { v.toggle(); touched++ }, Modifier.size(72.dp).clip(CircleShape).background(Color(0x80000000)), 40.dp, Color.White)
            }
            Column(Modifier.align(Alignment.BottomCenter).padding(bottom = 8.dp)) {
                when (below) {
                    Below.Moments -> LazyRow(contentPadding = PaddingValues(horizontal = Side), horizontalArrangement = Arrangement.spacedBy(12.dp)) { items(moments, { it.id }) { m -> Column(Modifier.width(150.dp).clickable { v.go(m.seconds); below = null }) {
                        Box(Modifier.fillMaxWidth().aspectRatio(16f / 9).clip(Round).background(Ink.playPanel)) { MomentPicture(api, m.id, v.scene?.sprites, if (v.length > 0) (m.seconds / v.length).toFloat() else 0f) }
                        Text("${time(m.seconds)}  ${m.title}", Modifier.padding(top = 4.dp), color = Color.White, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    } } }
                    Below.Rows -> LazyColumn(Modifier.heightIn(max = 220.dp).padding(horizontal = 8.dp).clip(Round).background(Color(0xc0000000))) { items(rows, { it.label }) { r -> Lane(r, v.length, Color.White, Color(0x55ffffff), Ink.playAccent, v.at) { v.go(it); below = null } } }
                    null -> {}
                }
                Slide(v, moments, sheet)
                if (tracks != null && v.length > 0) Strip(tracks, v.length, Modifier.padding(horizontal = Side), Color(0x33ffffff), Ink.playAccent)
                Row(Modifier.fillMaxWidth().padding(horizontal = Side), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                    Text("${time(v.at)} / ${time(v.length)}", Modifier.weight(1f).testTag("time"), color = Color.White, fontSize = 14.sp)
                    fun turn(b: Below) { below = if (below == b) null else b; touched++ }
                    if (moments.isNotEmpty()) TextButton({ turn(Below.Moments) }) { Text("Moments", color = if (below == Below.Moments) Ink.playAccent else Color.White) }
                    if (rows.isNotEmpty()) TextButton({ turn(Below.Rows) }) { Text("What happens", color = if (below == Below.Rows) Ink.playAccent else Color.White) }
                }
            }
        }
    }
}
/** As large as fits, whichever way the phone is held. */
private fun Modifier.fitting(ratio: Float) = layout { m, c -> val w = minOf(c.maxWidth, (c.maxHeight * ratio).toInt()); val p = m.measure(Constraints.fixed(w, (w / ratio).toInt().coerceAtMost(c.maxHeight))); layout(p.width, p.height) { p.place(0, 0) } }

/** Where the video is, to drag or tap. The small picture shows where it goes. */
@Composable private fun Slide(v: Playing, moments: List<Moment>, sheet: ImageBitmap?) = BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = Side)) {
    val wide = maxWidth; val part = if (v.length > 0) (v.at / v.length).toFloat().coerceIn(0f, 1f) else 0f
    Column {
        if (sheet != null && v.jumping) { val show = 160.dp; Tile(sheet, part, Modifier.offset(x = (wide * part - show / 2).coerceIn(0.dp, wide - show)).width(show).aspectRatio(sheet.width.toFloat() / sheet.height).clip(Round)) }
        Canvas(Modifier.fillMaxWidth().height(40.dp).testTag("slide")
            .pointerInput(v) { detectTapGestures { v.seek(it.x / size.width * v.length.toDouble()) } }
            .pointerInput(v) { detectHorizontalDragGestures { c, _ -> c.consume(); v.seek(c.position.x / size.width * v.length.toDouble()) } }
            .semantics { contentDescription = "Where the video is"; progressBarRangeInfo = ProgressBarRangeInfo(part, 0f..1f); setProgress { v.seek(it * v.length); true } }) {
            val y = size.height / 2; val h = 4.dp.toPx(); val round = CornerRadius(h / 2)
            drawRoundRect(Color(0x55ffffff), Offset(0f, y - h / 2), Size(size.width, h), round); drawRoundRect(Ink.playAccent, Offset(0f, y - h / 2), Size(size.width * part, h), round)
            if (v.length > 0) for (m in moments) drawRect(Ink.playMoment, Offset(size.width * (m.seconds / v.length).toFloat() - 1.dp.toPx(), y - 6.dp.toPx()), Size(2.dp.toPx(), 12.dp.toPx()))
            drawCircle(Color.White, 8.dp.toPx(), Offset(size.width * part, y))
        }
    }
}

/** Android's bars go while a video is open, and a wide one lies on its side unless the phone is told not to turn. */
@Composable private fun Whole(ratio: Float) {
    val activity = LocalActivity.current ?: return; val view = LocalView.current
    DisposableEffect(Unit) {
        val bars = WindowCompat.getInsetsController(activity.window, view); bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE; bars.hide(WindowInsetsCompat.Type.systemBars())
        onDispose { bars.show(WindowInsetsCompat.Type.systemBars()); activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED }
    }
    LaunchedEffect(ratio > 1) { activity.requestedOrientation = if (ratio > 1) ActivityInfo.SCREEN_ORIENTATION_USER_LANDSCAPE else ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED }
}
