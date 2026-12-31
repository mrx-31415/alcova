package io.github.mrx31415.alcova.tv

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Tight
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import kotlin.random.Random

/** Small celebrations over a page, as in the web app. They say nothing that isn't said elsewhere, and are left out where animations are off. */
class Juice(/** Pixels of a dp */ private val dp: Float, private val still: Boolean) {
    private class Bit(val from: Offset, val to: Offset, val wait: Int, val long: Int, val colour: Color, val turn: Float, /** Paper, which falls. Else a spark */ val paper: Boolean, val bend: Offset = Offset.Zero) { var born = 0L }
    private val bits = ArrayList<Bit>()
    internal var on by mutableStateOf(false); private set
    private var frame by mutableLongStateOf(0L)
    private fun add(l: List<Bit>) { if (still) return; bits += l; on = true }
    private val colours get() = listOf(Ink.accent, Ink.moment, Ink.third)
    private fun some(wide: Float) = (Random.nextFloat() - .5f) * wide * dp

    /** Falls out of one place in all directions. */
    fun confetti(at: Offset, n: Int = 90, wide: Float = 360f) = add(List(n) { i ->
        val a = 2 * PI * i / n + Random.nextFloat() * .4; val d = wide * dp * (.3f + Random.nextFloat() * .7f)
        Bit(at, at + Offset(cos(a).toFloat() * d, sin(a).toFloat() * d * .8f - wide * dp * .25f), Random.nextInt(90), 1200 + Random.nextInt(500), colours[i % 3], some(900f) / dp, true)
    })
    /** Sparks on their way from one place to another. */
    fun sparks(from: Offset, to: Offset, n: Int = 9) = add(List(n) { i -> Bit(from, to, i * 14, 480 + Random.nextInt(160), Ink.third, 0f, false, Offset(some(170f), some(170f))) })
    /** Stars out of a small place. */
    fun burst(at: Offset, n: Int = 14) = add(List(n) { i -> val a = 2 * PI * i / n; val d = (26 + Random.nextInt(40)) * dp; Bit(at, at + Offset(cos(a).toFloat() * d, sin(a).toFloat() * d), 0, 600 + Random.nextInt(250), colours[i % 3], 0f, false) })

    @Composable fun Over() {
        LaunchedEffect(on) { while (on) { withFrameMillis { t -> bits.forEach { if (it.born == 0L) it.born = t }; bits.removeAll { t - it.born > it.wait + it.long }; frame = t }; if (bits.isEmpty()) on = false } }
        if (on) Canvas(Modifier.fillMaxSize()) {
            val now = frame
            for (b in bits) {
                val t = ((now - b.born - b.wait).toFloat() / b.long).coerceAtMost(1f); if (b.born == 0L || t < 0) continue
                if (b.paper) {
                    val out = 1 - (1 - t) * (1 - t) * (1 - t); val p = b.from + (b.to - b.from) * out + Offset(0f, 260 * dp * t * t)
                    rotate(b.turn * t, p) { drawRect(b.colour, p - Offset(3.5f * dp, 5.5f * dp), Size(7 * dp, 11 * dp), alpha = (2.5f * (1 - t)).coerceAtMost(1f)) }
                } else {
                    val go = t * t * (3 - 2 * t); val p = b.from + (b.to - b.from) * go + b.bend * (4 * t * (1 - t)) * .6f; val fade = (3 * (1 - t)).coerceAtMost(1f)
                    drawCircle(b.colour, 7 * dp * (1 - t * .5f), p, alpha = .25f * fade); drawCircle(b.colour, 3 * dp, p, alpha = fade)
                }
            }
        }
    }
}

/** A word that comes up large for a moment. */
@Composable fun Shout(text: String?, key: Any?) {
    if (text == null) return
    val t = remember(key) { Animatable(0f) }
    LaunchedEffect(key) { t.animateTo(1f, tween(1000)) }
    if (t.value < 1f) Box(Modifier.fillMaxSize(), Alignment.Center) {
        Text(text, Modifier.graphicsLayer { val v = t.value; val s = if (v < .2f) .5f + v * 2.9f else 1.08f - ((v - .2f) * .4f).coerceAtMost(.08f); scaleX = s; scaleY = s; alpha = if (v < .15f) v / .15f else if (v > .7f) (1 - v) / .3f else 1f; translationY = if (v > .7f) -(v - .7f) * 130.dp.toPx() else 0f },
            color = Ink.accent, style = Tight.copy(shadow = Shadow(Color.Black, Offset(0f, 6f), 30f)), fontSize = 76.sp, maxLines = 1)
    }
}
