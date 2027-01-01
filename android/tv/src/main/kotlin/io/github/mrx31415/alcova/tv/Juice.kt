package io.github.mrx31415.alcova.tv

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import io.github.mrx31415.alcova.core.Says
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Tight
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import kotlin.random.Random
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Small celebrations over a page, as in the web app. They say nothing that isn't said elsewhere, and are left out where animations are off. */
class Juice(/** Pixels of a dp */ private val dp: Float, val still: Boolean) {
    private class Bit(val from: Offset, val to: Offset, val wait: Int, val long: Int, val colour: Color, val turn: Float, /** Paper, which falls. Else a spark */ val paper: Boolean, val bend: Offset = Offset.Zero, /** A circle that grows, to this size */ val ring: Float = 0f) { var born = 0L }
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
    /** A circle that grows out of a place. */
    fun ring(at: Offset, wide: Float = 46f, colour: Color = Ink.third) = add(listOf(Bit(at, at, 0, 620, colour, 0f, false, ring = wide * dp)))
    /** A ring, and stars out of a small place. */
    fun burst(at: Offset, n: Int = 14) = ring(at).also { stars(at, n) }
    private fun stars(at: Offset, n: Int) = add(List(n) { i -> val a = 2 * PI * i / n; val d = (26 + Random.nextInt(40)) * dp; Bit(at, at + Offset(cos(a).toFloat() * d, sin(a).toFloat() * d), 0, 600 + Random.nextInt(250), colours[i % 3], 0f, false) })

    @Composable fun Over() {
        LaunchedEffect(on) { while (on) { withFrameMillis { t -> bits.forEach { if (it.born == 0L) it.born = t }; bits.removeAll { t - it.born > it.wait + it.long }; frame = t }; if (bits.isEmpty()) on = false } }
        if (on) Canvas(Modifier.fillMaxSize()) {
            val now = frame
            for (b in bits) {
                val t = ((now - b.born - b.wait).toFloat() / b.long).coerceAtMost(1f); if (b.born == 0L || t < 0) continue
                if (b.ring > 0) { val out = 1 - (1 - t) * (1 - t); drawCircle(b.colour, b.ring * out, b.from, alpha = 1 - t, style = Stroke(3 * dp * (1 - t * .6f))) }
                else if (b.paper) {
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
        // Its soft shadow is drawn once, and only moved after that.
        Text(text, Modifier.graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen; val v = t.value; val s = if (v < .2f) .5f + v * 2.9f else 1.08f - ((v - .2f) * .4f).coerceAtMost(.08f); scaleX = s; scaleY = s; alpha = if (v < .15f) v / .15f else if (v > .7f) (1 - v) / .3f else 1f; translationY = if (v > .7f) -(v - .7f) * 130.dp.toPx() else 0f },
            color = Ink.accent, style = Tight.copy(shadow = Shadow(Color.Black, Offset(0f, 6f), 30f)), fontSize = 76.sp, maxLines = 1)
    }
}

/** Light from the side that was picked, or from both. In a quick round it stays, and grows with the combo. */
@Composable fun Glow(says: Says?, /** From 1 to 4 */ heat: Int) {
    val left = remember { Animatable(0f) }; val right = remember { Animatable(0f) }
    LaunchedEffect(says) {
        // When the next two come it fades out, and isn't cut off.
        if (says == null) { launch { left.animateTo(0f, tween(420)) }; right.animateTo(0f, tween(420)) }
        else { launch { if (says == Says.Left || says == Says.Tie) left.animateTo(.5f, tween(110)) }; if (says == Says.Right || says == Says.Tie) right.animateTo(.5f, tween(110)) }
    }
    val warm by animateFloatAsState((heat - 1) * .13f, tween(300), label = "warm")
    Canvas(Modifier.fillMaxSize()) {
        val wide = size.width * .2f
        fun side(colour: Color, a: Float, l: Boolean) { if (a > .01f) drawRect(Brush.horizontalGradient(if (l) listOf(colour.copy(alpha = a), Color.Transparent) else listOf(Color.Transparent, colour.copy(alpha = a)), if (l) 0f else size.width - wide, if (l) wide else size.width), Offset(if (l) 0f else size.width - wide, 0f), Size(wide, size.height)) }
        side(HOT[1], warm, true); side(HOT[1], warm, false); side(Ink.accent, left.value, true); side(Ink.accent, right.value, false)
    }
}
/** Warm, hot and beyond, the same in every theme. */
private val HOT = listOf(Color(0xffff8c2e), Color(0xffff5a36), Color(0xffad5cff))

/** How many in a row. It jumps with each one, and gets hotter the longer the row is. */
@Composable fun Streak(n: Int, /** How long the row was that just ended */ ended: Int) {
    if (n < 2) { if (n == 0 && ended > 2) { val t = remember(ended) { Animatable(1f) }; LaunchedEffect(ended) { delay(1200); t.animateTo(0f, tween(900)) }; Text("Row ended at $ended", Modifier.graphicsLayer { alpha = t.value }, color = Ink.dim, fontSize = 14.sp, fontWeight = FontWeight.SemiBold) }; return }
    val big = n in listOf(5, 10, 25, 50, 100, 200); val grow = remember(n) { Animatable(if (big) 1.9f else 1.4f) }; LaunchedEffect(n) { grow.animateTo(1f, spring(.42f, if (big) 260f else 420f)) }
    val (back, ink) = when { n >= 25 -> Brush.horizontalGradient(listOf(Color(0xff7a4cf0), Color(0xffd92fb4))) to Color.White; n >= 10 -> Brush.horizontalGradient(listOf(HOT[1], Color(0xffff9a3d))) to Color(0xff1a0d06); n >= 5 -> SolidColor(HOT[0].copy(alpha = .3f)) to HOT[0]; else -> SolidColor(Ink.up) to Ink.third }
    Text("×$n", Modifier.graphicsLayer { scaleX = grow.value; scaleY = grow.value; rotationZ = if (big) (grow.value - 1) * -8 else 0f }.background(back, CircleShape).padding(horizontal = 14.dp, vertical = 3.dp), color = ink, style = Tight, fontSize = 23.sp, lineHeight = 28.sp)
}
