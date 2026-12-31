package io.github.mrx31415.alcova.phone

import android.content.pm.ActivityInfo
import android.view.HapticFeedbackConstants
import android.view.SurfaceView
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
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
import io.github.mrx31415.alcova.core.signed
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.MomentPicture
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Playing
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.Tile
import io.github.mrx31415.alcova.shared.colour
import io.github.mrx31415.alcova.shared.rememberPlaying
import io.github.mrx31415.alcova.shared.rememberTracks
import io.github.mrx31415.alcova.shared.sheet
import kotlin.math.abs
import kotlinx.coroutines.delay

private enum class Below { Moments, Rows }

/** The video over the whole screen. A tap shows the controls, two at a side go ten seconds, and a finger that rests or moves turns through it. */
@Composable fun PlayPage(a: Alcova, api: Api, page: Page.Play, leave: () -> Unit) {
    val v = rememberPlaying(api, page, { a.asking == null }, leave); val sheet = sheet(api, v.scene?.sprites); val moments = remember(v.scene) { v.moments }
    val tracks = rememberTracks(a, api, v.id, false); val wheel = remember { Wheel() }; val view = LocalView.current
    var wanted by remember { mutableStateOf(true) }; var touched by remember { mutableIntStateOf(0) }; var below by remember { mutableStateOf<Below?>(null) }
    // A still picture without them would look as if it hangs.
    val shown = wanted || !v.playing && !v.busy
    LaunchedEffect(wanted, touched, v.playing, v.aim, below) { if (wanted && v.playing && v.aim == null && below == null) { delay(3500); wanted = false } }
    val turn = whole(v.ratio)
    BackHandler(below != null) { below = null }
    fun tap() { if (below != null) below = null else wanted = !shown; touched++ }
    // A small knock when the finger passes a moment.
    LaunchedEffect(moments) { var was: Int? = null; snapshotFlow { if (v.held) v.aim?.let { t -> moments.count { it.seconds <= t } } else null }.collect { n -> if (n != null && was != null && n != was) view.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK); was = n } }
    // The bars at the top and bottom have buttons and lines of their own.
    var foot by remember { mutableIntStateOf(0) }; val open by rememberUpdatedState(shown); val head = with(LocalDensity.current) { 64.dp.toPx() }
    Box(Modifier.fillMaxSize().background(Color.Black).wheel(wheel, v, { p, s -> !open || p.y > head && p.y < s.height - foot }, { view.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK) }, a::turned)) {
        AndroidView({ SurfaceView(it).also(v.player::setVideoSurfaceView) }, Modifier.align(Alignment.Center).fitting(v.ratio))
        v.frames.picture?.let { Image(it, null, Modifier.align(Alignment.Center).fitting(v.ratio), contentScale = ContentScale.FillBounds) }
        Box(Modifier.fillMaxSize().testTag("player").semantics { contentDescription = "Video"; onClick("Show or hide the controls") { tap(); true } }
            .pointerInput(Unit) { detectTapGestures(onDoubleTap = { v.move(if (it.x < size.width / 2) -10.0 else 10.0); touched++ }) { tap() } })
        val word = v.problem?.let { "$it." }; val still = v.held
        if (shown || v.aim != null || word != null || v.busy) Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0f to Color(0x99000000), .3f to Color.Transparent, .6f to Color.Transparent, 1f to Color(0xcc000000))).safeDrawingPadding()) {
            if (v.aim == null) Row(Modifier.align(Alignment.TopStart), verticalAlignment = Alignment.CenterVertically) { Sign(R.drawable.back, "Back", leave, colour = Color.White); Text(v.scene?.title ?: "", Modifier.weight(1f), color = Color.White, fontSize = 18.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis); Sign(R.drawable.full, "Turn the video", turn, colour = Color.White) }
            if (below == null && v.aim == null) Column(Modifier.align(Alignment.Center), Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
                if (word != null) { Text(word, color = Ink.playBad); Press("Try again", v::toggle) } else if (v.busy) CircularProgressIndicator(color = Color.White)
                else { Sign(if (v.playing) R.drawable.pause else R.drawable.play, if (v.playing) "Pause" else "Play", { v.toggle(); touched++ }, Modifier.size(72.dp).clip(CircleShape).background(Color(0x80000000)), 40.dp, Color.White); if (!v.playing && !a.knowsTurning) Text("Hold the video and turn to find a spot", color = Color.White, fontSize = 13.sp) }
            }
            Column(Modifier.align(Alignment.BottomCenter).onSizeChanged { foot = it.height }.padding(bottom = 8.dp)) {
                if (!still || wheel.turning == null) when (below) {
                    Below.Moments -> LazyRow(contentPadding = PaddingValues(horizontal = Side), horizontalArrangement = Arrangement.spacedBy(12.dp)) { items(moments, { it.id }) { m -> Column(Modifier.width(150.dp).clickable { v.go(m.seconds); below = null }) {
                        Box(Modifier.fillMaxWidth().aspectRatio(16f / 9).clip(Round).background(Ink.playPanel)) { MomentPicture(api, m.id, v.scene?.sprites, if (v.length > 0) (m.seconds / v.length).toFloat() else 0f) }
                        Text("${time(m.seconds)}  ${m.title}", Modifier.padding(top = 4.dp), color = Color.White, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    } } }
                    // It lets the picture through while a finger goes along it.
                    Below.Rows -> if (tracks != null && v.length > 0) Lanes(tracks, v.length, v.at, Modifier.padding(horizontal = Side).clip(Round).background(Color(if (still) 0x59000000 else 0xb3000000)).heightIn(max = 210.dp).verticalScroll(rememberScrollState()).padding(8.dp), Color.White, Color(0xb3ffffff), Color(0x40ffffff), v::look, v::settle) { v.go(it) }
                    null -> {}
                }
                Slide(v, moments)
                if (tracks != null && v.length > 0 && below != Below.Rows) Band(tracks, null, v.length, v.at, Modifier.padding(horizontal = Side).along(v.length, v::look, v::settle), Color(0x33ffffff), false)
                Row(Modifier.fillMaxWidth().padding(horizontal = Side), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
                    Text("${time(v.at)} / ${time(v.length)}", Modifier.weight(1f).testTag("time"), color = Color.White, fontSize = 14.sp)
                    fun open(b: Below) { below = if (below == b) null else b; touched++ }
                    if (moments.isNotEmpty()) TextButton({ open(Below.Moments) }) { Text("Moments", color = if (below == Below.Moments) Ink.playAccent else Color.White) }
                    if (tracks != null && tracks.seen.isNotEmpty()) TextButton({ open(Below.Rows) }) { Text("What happens", color = if (below == Below.Rows) Ink.playAccent else Color.White) }
                }
            }
            // Where a finger is: the time, how far that is, and what is there.
            v.aim?.let { t -> Column(Modifier.align(Alignment.TopCenter).padding(top = 12.dp).clip(Round).background(Color(0xb3000000)).padding(horizontal = 14.dp, vertical = 8.dp).testTag("aim"), Arrangement.spacedBy(2.dp), Alignment.CenterHorizontally) {
                if (sheet != null && v.length > 0 && v.frames.picture == null) Tile(sheet, (t / v.length).toFloat(), Modifier.width(150.dp).aspectRatio(sheet.width.toFloat() / sheet.height).clip(RoundedCornerShape(6.dp)))
                Text(time(t), color = Color.White, fontSize = 22.sp, fontWeight = FontWeight.Bold)
                val by = t - v.position; val near = moments.lastOrNull { it.seconds <= t && t - it.seconds < maxOf(5.0, v.length / 80) }?.title
                Text(listOfNotNull(if (abs(by) < .1) null else signed(by), wheel.turning?.let { wheel.speed?.name ?: "Turn around here" }).joinToString(" · "), color = Color(0xccffffff), fontSize = 13.sp)
                listOfNotNull(near, tracks?.there(t)?.ifEmpty { null }).joinToString(" · ").let { if (it.isNotEmpty()) Text(it, color = Ink.playMoment, fontSize = 13.sp, maxLines = 1) }
            } }
        }
        WheelShape(wheel)
    }
}
/** As large as fits, whichever way the phone is held. */
private fun Modifier.fitting(ratio: Float) = layout { m, c -> val w = minOf(c.maxWidth, (c.maxHeight * ratio).toInt()); val p = m.measure(Constraints.fixed(w, (w / ratio).toInt().coerceAtMost(c.maxHeight))); layout(p.width, p.height) { p.place(0, 0) } }

/** Where the video is, to drag or tap. */
@Composable private fun Slide(v: Playing, moments: List<Moment>) { val part = if (v.length > 0) (v.at / v.length).toFloat().coerceIn(0f, 1f) else 0f
    Canvas(Modifier.fillMaxWidth().padding(horizontal = Side).height(40.dp).testTag("slide").along(v.length, v::look, v::settle)
        .semantics { contentDescription = "Where the video is"; progressBarRangeInfo = ProgressBarRangeInfo(part, 0f..1f); setProgress { v.seek(it * v.length); true } }) {
        val y = size.height / 2; val h = (if (v.held) 6.dp else 4.dp).toPx(); val round = CornerRadius(h / 2)
        drawRoundRect(Color(0x55ffffff), Offset(0f, y - h / 2), Size(size.width, h), round); drawRoundRect(Ink.playAccent, Offset(0f, y - h / 2), Size(size.width * part, h), round)
        if (v.length > 0) for (m in moments) drawRect(Ink.playMoment, Offset(size.width * (m.seconds / v.length).toFloat() - 1.dp.toPx(), y - 6.dp.toPx()), Size(2.dp.toPx(), 12.dp.toPx()))
        drawCircle(Color.White, (if (v.held) 11.dp else 8.dp).toPx(), Offset(size.width * part, y))
    }
}

/** Android's bars go while a video is open. A wide one lies on its side by itself, unless the phone was told not to turn. The answer turns it by hand. */
@Composable private fun whole(ratio: Float): () -> Unit {
    val activity = LocalActivity.current ?: return {}; val view = LocalView.current
    var side by rememberSaveable { mutableStateOf<Boolean?>(null) }
    val free = remember { android.provider.Settings.System.getInt(activity.contentResolver, android.provider.Settings.System.ACCELEROMETER_ROTATION, 1) == 1 }
    DisposableEffect(Unit) {
        val bars = WindowCompat.getInsetsController(activity.window, view); bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE; bars.hide(WindowInsetsCompat.Type.systemBars())
        onDispose { bars.show(WindowInsetsCompat.Type.systemBars()); activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED }
    }
    val lies = side ?: (free && ratio > 1)
    LaunchedEffect(lies, side) { activity.requestedOrientation = if (lies) ActivityInfo.SCREEN_ORIENTATION_USER_LANDSCAPE else if (side == false) ActivityInfo.SCREEN_ORIENTATION_PORTRAIT else ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED }
    return { side = !lies }
}
