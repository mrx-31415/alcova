package io.github.mrx31415.alcova.shared

import android.content.res.AssetManager
import android.graphics.BitmapFactory
import android.graphics.Paint
import android.graphics.RectF
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.core.graphics.createBitmap
import io.github.mrx31415.alcova.core.Theme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext

/** The painting of the theme, behind every page. Its layers are put together once for this screen, so drawing it is one picture. */
@Composable fun Behind(a: Alcova) {
    val kind = a.theme.painting(a.light) ?: return; val files = LocalContext.current.assets; val light = a.light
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
