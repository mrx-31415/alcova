package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Border
import androidx.tv.material3.ClickableSurfaceDefaults
import androidx.tv.material3.MaterialTheme
import androidx.tv.material3.Surface
import androidx.tv.material3.Text
import androidx.tv.material3.darkColorScheme
import coil3.SingletonImageLoader
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.size.Size
import coil3.toBitmap
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Card
import io.github.mrx31415.alcova.core.Theme
import io.github.mrx31415.alcova.core.time
import kotlinx.coroutines.delay

/** Aurora, Alcova's own look, as in server/web/src/themes.css. */
object Ink {
    /** Read while drawing, so everything follows when another is chosen. */
    var now by mutableStateOf(Theme.of(null).dark)
    var corner by mutableIntStateOf(Theme.of(null).corner)
    val bg get() = Color(now.bg); val panel get() = Color(now.panel); val up get() = Color(now.up); val text get() = Color(now.text); val dim get() = Color(now.dim)
    val accent get() = Color(now.accent); val moment get() = Color(now.second); val on get() = Color(now.on); val bad get() = Color(now.bad)
    /** On a video, which is dark behind the controls in a light theme too. */
    private var night by mutableStateOf(Theme.of(null).dark)
    val playAccent get() = Color(night.accent); val playMoment get() = Color(night.second); val playPanel get() = Color(night.panel); val playBad get() = Color(night.bad)
    fun wear(t: Theme, light: Boolean) { now = if (light) t.light else t.dark; night = t.dark; corner = t.corner }
}
val Round get() = RoundedCornerShape(Ink.corner.dp)
/** The edge of a television may be cut off, so nothing that matters is there. */
val Edge = 48.dp

@Composable fun Look(content: @Composable () -> Unit) = MaterialTheme(
    colorScheme = darkColorScheme(primary = Ink.accent, onPrimary = Ink.on, background = Ink.bg, onBackground = Ink.text, surface = Ink.bg, onSurface = Ink.text, surfaceVariant = Ink.up, onSurfaceVariant = Ink.dim, border = Ink.accent),
) { Surface(Modifier.fillMaxSize(), colors = androidx.tv.material3.SurfaceDefaults.colors(Ink.bg, Ink.text), shape = androidx.compose.ui.graphics.RectangleShape) { content() } }

@Composable fun Heading(text: String, modifier: Modifier = Modifier) = Text(text, modifier, fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
@Composable fun Dim(text: String, modifier: Modifier = Modifier, lines: Int = Int.MAX_VALUE) = Text(text, modifier, color = Ink.dim, fontSize = 14.sp, lineHeight = 20.sp, maxLines = lines, overflow = TextOverflow.Ellipsis)

/** What had the focus may be gone, such as a scene that was watched to its end. Without this nothing would have it. */
@Composable fun Modifier.otherwise(page: Page): Modifier {
    val me = remember { page.held = false; FocusRequester() }
    LaunchedEffect(Unit) { delay(400); if (!page.held) runCatching { me.requestFocus() } }
    return focusRequester(me)
}

/** Takes the focus when its page opens, if it had it when the page was left. */
@Composable fun Modifier.remembered(page: Page?, key: String, first: Boolean = false): Modifier {
    val me = remember { FocusRequester() }
    LaunchedEffect(Unit) { if (page != null && (page.wanted == key || page.wanted == null && page.focus == null && first)) { runCatching { me.requestFocus() }; page.wanted = null } }
    return focusRequester(me).onFocusChanged { if (it.isFocused) { if (page?.wanted == null) page?.focus = key; page?.held = true } }
}

@Composable fun Press(label: String, onClick: () -> Unit, modifier: Modifier = Modifier, strong: Boolean = false) = Surface(
    onClick = onClick, modifier = modifier, shape = ClickableSurfaceDefaults.shape(Round), scale = ClickableSurfaceDefaults.scale(focusedScale = 1.04f),
    colors = ClickableSurfaceDefaults.colors(containerColor = if (strong) Ink.up else Ink.panel, contentColor = Ink.text, focusedContainerColor = Ink.accent, focusedContentColor = Ink.on),
) { Text(label, Modifier.padding(horizontal = 20.dp, vertical = 10.dp), fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1) }

/** A picture that can be pressed, for anything but scenes. What is written stands under it. */
@Composable fun PictureCard(name: String, sub: String, modifier: Modifier, ratio: Float, onClick: () -> Unit, picture: @Composable () -> Unit) {
    var focused by remember { mutableStateOf(false) }
    Column(modifier) {
        Surface(onClick, Modifier.fillMaxWidth().aspectRatio(ratio).onFocusChanged { focused = it.isFocused }.semantics { contentDescription = "$name, $sub" },
            shape = ClickableSurfaceDefaults.shape(Round), scale = ClickableSurfaceDefaults.scale(focusedScale = 1.06f),
            colors = ClickableSurfaceDefaults.colors(containerColor = Ink.panel, focusedContainerColor = Ink.panel),
            border = ClickableSurfaceDefaults.border(focusedBorder = Border(BorderStroke(3.dp, Ink.accent), shape = Round))) { picture() }
        Text(name, Modifier.padding(top = 10.dp), color = if (focused) Ink.text else Ink.dim, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Dim(sub, lines = 1)
    }
}

/** The picture of a moment. If none was made it is cut from the sheet for the timeline, which most scenes have. */
@Composable fun MomentPicture(api: Api, id: Long, sprites: String?, part: Float, modifier: Modifier = Modifier, cover: String? = null) {
    var none by remember(id) { mutableStateOf(false) }
    if (!none) AsyncImage(api.at("/api/v1/moments/$id/picture?w=480").toString(), null, modifier.fillMaxSize(), contentScale = ContentScale.Crop, onError = { none = true })
    else if (sprites != null) sheet(api, sprites)?.let { Tile(it, part, modifier.fillMaxSize()) }
    else if (cover != null) AsyncImage(api.picture(cover, 480), null, modifier.fillMaxSize(), contentScale = ContentScale.Crop)
}
/** The sheet of 9 by 9 pictures from the whole video. */
@Composable fun sheet(api: Api, address: String?): ImageBitmap? {
    val context = LocalContext.current
    return produceState<ImageBitmap?>(null, address) {
        if (address != null) value = (SingletonImageLoader.get(context).execute(ImageRequest.Builder(context).data(api.at(address).toString()).size(Size.ORIGINAL).build()) as? SuccessResult)?.image?.toBitmap()?.asImageBitmap()
    }.value
}
@Composable fun Tile(sheet: ImageBitmap, part: Float, modifier: Modifier) = Canvas(modifier) {
    val (w, h) = sheet.width / 9 to sheet.height / 9; val i = (part * 81).toInt().coerceIn(0, 80)
    drawImage(sheet, IntOffset(i % 9 * w, i / 9 * h), IntSize(w, h), dstSize = IntSize(size.width.toInt(), size.height.toInt()))
}

/** A scene in a list. Its place is there before the scene is, so nothing moves when it comes. */
@Composable fun SceneCard(api: Api, card: Card?, modifier: Modifier = Modifier, onClick: (Card) -> Unit) {
    var focused by remember { mutableStateOf(false) }
    Column(modifier) {
        Surface(
            onClick = { card?.let(onClick) },
            modifier = Modifier.fillMaxWidth().aspectRatio(16f / 9).onFocusChanged { focused = it.isFocused }.testTag("card").semantics { contentDescription = card?.title ?: "Loading" },
            shape = ClickableSurfaceDefaults.shape(Round), scale = ClickableSurfaceDefaults.scale(focusedScale = 1.06f),
            colors = ClickableSurfaceDefaults.colors(containerColor = Ink.panel, focusedContainerColor = Ink.panel),
            border = ClickableSurfaceDefaults.border(focusedBorder = Border(BorderStroke(3.dp, Ink.accent), shape = Round)),
        ) {
            if (card != null) {
                card.cover?.let { AsyncImage(api.picture(it, 480), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
                val length = card.duration
                if (length != null) Text(time(length), Modifier.align(Alignment.BottomEnd).padding(8.dp).clip(RoundedCornerShape(5.dp)).background(Color(0xb3000000)).padding(horizontal = 6.dp, vertical = 2.dp), color = Color.White, fontSize = 12.sp)
                if (length != null && card.my.resumeAt > 0) Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(4.dp).background(Color(0x66000000))) { Box(Modifier.fillMaxWidth((card.my.resumeAt / length).toFloat().coerceIn(0f, 1f)).height(4.dp).background(Ink.accent)) }
            }
        }
        Text(card?.title ?: "", Modifier.padding(top = 10.dp), color = if (focused) Ink.text else Ink.dim, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Dim(listOfNotNull(card?.studio?.name, card?.date).joinToString(" · "), lines = 1)
    }
}
