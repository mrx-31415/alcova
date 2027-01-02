package io.github.mrx31415.alcova.shared

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import coil3.SingletonImageLoader
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.size.Size
import coil3.toBitmap
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Theme

/** Aurora, Alcova's own look, as in server/web/src/themes.css. */
object Ink {
    /** Read while drawing, so everything follows when another is chosen. */
    var now by mutableStateOf(Theme.of(null).dark)
    var theme by mutableStateOf(Theme.of(null)); private set
    val corner get() = theme.corner
    val bg get() = Color(now.bg); val panel get() = Color(now.panel); val up get() = Color(now.up); val text get() = Color(now.text); val dim get() = Color(now.dim)
    val accent get() = Color(now.accent); val moment get() = Color(now.second); val on get() = Color(now.on); val bad get() = Color(now.bad); val glass get() = Color(now.glass); val line get() = Color(now.line); val third get() = Color(now.third)
    /** On a video, which is dark behind the controls in a light theme too. */
    private var night by mutableStateOf(Theme.of(null).dark)
    val playAccent get() = Color(night.accent); val playMoment get() = Color(night.second); val playSpark get() = Color(night.third); val playPanel get() = Color(night.panel); val playBad get() = Color(night.bad)
    fun wear(t: Theme, light: Boolean) { now = if (light) t.light else t.dark; night = t.dark; theme = t }
}
val Round get() = RoundedCornerShape(Ink.corner.dp)
/** For the bar and what is in it, as round as the theme has it. */
fun round(dp: Int) = RoundedCornerShape((dp * Ink.theme.round).dp)

private val cuts = mutableMapOf<Int, FontFamily>()
/** Archivo, the web app's font. One file holds every weight and width. */
@OptIn(ExperimentalTextApi::class) fun archivo(width: Int = 100) = cuts.getOrPut(width) { FontFamily(listOf(400, 500, 600, 700, 800).map { w -> Font(R.font.archivo, FontWeight(w), variationSettings = FontVariation.Settings(FontVariation.weight(w), FontVariation.width(width.toFloat()))) }) }
/** For headings, as narrow as the theme has them. */
val Tight get() = TextStyle(fontFamily = archivo(Ink.theme.tight), fontWeight = FontWeight.ExtraBold, letterSpacing = if (Ink.theme.capitals) .04.em else 0.em)
/** For the names on cards. */
val Name get() = TextStyle(fontFamily = archivo(84), fontWeight = FontWeight.Bold)
fun heading(text: String) = if (Ink.theme.capitals) text.uppercase() else text

@Composable fun MomentPicture(api: Api, id: Long, sprites: String?, part: Float, modifier: Modifier = Modifier, cover: String? = null) = PlacePicture(api, "/api/v1/moments/$id/picture?w=480", sprites, part, modifier, cover)
/** The picture of a place in a video. If none was made it is cut from the sheet for the timeline, which most scenes have. */
@Composable fun PlacePicture(api: Api, path: String, sprites: String?, part: Float, modifier: Modifier = Modifier, cover: String? = null) {
    var none by remember(path) { mutableStateOf(false) }
    if (!none) AsyncImage(api.at(path).toString(), null, modifier.fillMaxSize(), contentScale = ContentScale.Crop, onError = { none = true })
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
