package io.github.mrx31415.alcova.phone

import android.content.res.AssetManager
import android.graphics.BitmapFactory
import android.graphics.Paint
import android.graphics.RectF
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.core.graphics.createBitmap
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Theme
import io.github.mrx31415.alcova.shared.Alcova
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext

/** The painting of the theme, behind every page. Its layers are put together once for this screen, so drawing it is one picture. */
@Composable fun Behind(a: Alcova) {
    val kind = a.theme.painting(a.light)?.takeIf { a.painted } ?: return; val files = LocalContext.current.assets; val light = a.light
    BoxWithConstraints(Modifier.fillMaxSize()) { val w = constraints.maxWidth; val h = constraints.maxHeight
        val p by produceState(last?.takeIf { it.first == listOf(kind, light, w, h) }?.second, kind, light, w, h) { value = withContext(Dispatchers.Default) { runCatching { paint(files, kind, light, w, h) }.getOrNull() }?.also { last = listOf(kind, light, w, h) to it } }
        p?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
    }
}
/** The whole of a painting, for choosing one. */
fun small(kind: String, light: Boolean) =
    "file:///android_asset/$kind-${if (light) "light" else "dark"}-small.webp"
private var last: Pair<List<Any>, ImageBitmap>? = null

/** As lib/paintings.ts places them, at rest: a field of 1600 by 1000 that fills the screen, with the middle of what a narrow one shows at `focus`. */
private fun paint(files: AssetManager, kind: String, light: Boolean, w: Int, h: Int): ImageBitmap {
    val out = createBitmap(w, h); val g = android.graphics.Canvas(out); val s = maxOf(w / 1600f, h / 1000f); val left = (w / 2f - Theme.focus(kind) * s).coerceIn(w - 1600 * s, 0f); val top = (h - 1000 * s) / 2
    val name = (if (kind == "daybreak") "fells" else kind) + if (light) "-light" else "-dark"; val brush = Paint(Paint.FILTER_BITMAP_FLAG)
    // The floor of this one lies in front of its sun.
    for (l in if (kind == "synthwave") listOf("", "-near", "-mid") else listOf("", "-mid", "-near", "-close")) {
        val b = try { files.open("$name$l.webp").use(BitmapFactory::decodeStream) } catch (_: java.io.IOException) { continue }
        val larger = "$kind$l" in listOf("thicket-near", "woods-mid", "woods-near", "cherry-near")
        val (x, y, x2, y2) = if (larger) listOf(-64f, -80f, 1664f, 1191f) else listOf(0f, -33.3f, 1600f, 1143.8f)
        g.drawBitmap(b, null, RectF(left + x * s, top + y * s, left + x2 * s, top + y2 * s), brush); b.recycle()
    }
    return out.asImageBitmap()
}
/** The page's own picture, soft and far behind it, so each scene and performer has a colour of its own. */
@Composable fun Wash(a: Alcova, api: Api, hash: String?) {
    if (hash == null || a.theme.id == "contrast") return
    val context = LocalContext.current; val request = remember(hash) { ImageRequest.Builder(context).data(api.picture(hash, 480)).size(20, 20).memoryCacheKey("wash-$hash").build() }
    // Made very small and drawn large it is blurred by itself, also where Android has no blur.
    AsyncImage(request, null, Modifier.fillMaxWidth().fillMaxHeight(.6f).graphicsLayer { alpha = if (a.light) .3f else .38f; compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent { drawContent(); drawRect(Brush.verticalGradient(.2f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn) }, contentScale = ContentScale.Crop, filterQuality = FilterQuality.High)
}
