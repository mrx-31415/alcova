package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ClickableSurfaceDefaults
import androidx.tv.material3.LocalContentColor
import androidx.tv.material3.Surface
import androidx.tv.material3.Text
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.Tight

/** A part of a drawing of 24 by 24, as in the web app: a line or an area, and how far it is turned around a point. */
class Stroked(val path: String, val filled: Boolean = false, val turn: Float = 0f, val around: Offset = Offset.Zero)

/** What plugins can name, drawn as in the web app's index.html. */
object Icons {
    val BOLT = listOf(Stroked("M13 3 5.500 13.500H11L10 21l8-11h-5.500z")); val BOLT_FULL = listOf(Stroked("M13 3 5.500 13.500H11L10 21l8-11h-5.500z", filled = true))
    val HEART_FULL = listOf(Stroked("M12 20s-7.5-4.6-7.5-10.2A4.3 4.3 0 0 1 12 7.2a4.3 4.3 0 0 1 7.5 2.6C19.5 15.4 12 20 12 20z", filled = true)); val HEART get() = of("heart")
    private val PLUG = listOf(Stroked("M9 3v4M15 3v4M12 16v5M7 7h10v4a5 5 0 0 1-10 0z"))
    private val ALL = mapOf(
        "label" to listOf(Stroked("M4 5.5A1.5 1.5 0 0 1 5.5 4h6.2l8 8a1.7 1.7 0 0 1 0 2.4l-5.3 5.3a1.7 1.7 0 0 1-2.4 0l-8-8zM8 10.8l2.2 2.2 3.2-3.5")),
        "history" to listOf(Stroked("M5 12a7 7 0 1 0 2-4.9L4.5 9.5M4.5 5v4.5H9M12 8.5V12l2.5 2")),
        "heart" to listOf(Stroked("M12 20s-7.5-4.6-7.5-10.2A4.3 4.3 0 0 1 12 7.2a4.3 4.3 0 0 1 7.5 2.6C19.5 15.4 12 20 12 20z")),
        "moment" to listOf(Stroked("M7 20.5V4h10.5l-2.5 4 2.5 4H7")),
        "scene" to listOf(Stroked("M6 5h12a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V8a3 3 0 0 1 3-3zM10.5 9.2v5.6l4.6-2.8z")),
        "person" to listOf(Stroked("M8 8a4 4 0 1 0 8 0a4 4 0 1 0 -8 0zM4.5 20.5c.6-4 3.7-6 7.5-6s6.9 2 7.5 6")),
        "tag" to listOf(Stroked("M4 5.5V12l8 8 8-8-8-8H5.5A1.5 1.5 0 0 0 4 5.5zM7.5 8.5a1 1 0 1 0 2 0a1 1 0 1 0 -2 0z")),
        "studio" to listOf(Stroked("M3.5 9.5h17V19a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 19zM3.5 9.5l1-4.5h15l1 4.5M9.5 5l-1.5 4.5M15.5 5L14 9.5")),
        "collection" to listOf(Stroked("M5.5 10h13a2 2 0 0 1 2 2v6.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2V12a2 2 0 0 1 2-2zM5.5 6.8h13M8 3.8h8")),
        "search" to listOf(Stroked("M4.5 11a6.5 6.5 0 1 0 13 0a6.5 6.5 0 1 0 -13 0zM16 16l4.5 4.5")),
        "chart" to listOf(Stroked("M5 20v-7M12 20V4M19 20v-10")),
        "plus" to listOf(Stroked("M12 5.5v13M5.5 12h13")),
        "minus" to listOf(Stroked("M6 12h12")),
        "alike" to listOf(Stroked("M3.2 12a5.8 5.8 0 1 0 11.6 0a5.8 5.8 0 1 0 -11.6 0zM9.2 12a5.8 5.8 0 1 0 11.6 0a5.8 5.8 0 1 0 -11.6 0z"), Stroked("M12 7.1a5.8 5.8 0 0 1 0 9.8 5.8 5.8 0 0 1 0-9.8z", filled = true)),
        "versus" to listOf(
            Stroked("M4.2 6h3.5a1.9 1.9 0 0 1 1.9 1.9v8.7a1.9 1.9 0 0 1-1.9 1.9H4.2a1.9 1.9 0 0 1-1.9-1.9V7.9A1.9 1.9 0 0 1 4.2 6z", turn = -8f, around = Offset(6f, 12f)),
            Stroked("M14.3 4.5h5.8a2.3 2.3 0 0 1 2.3 2.3v10.4a2.3 2.3 0 0 1-2.3 2.3h-5.8a2.3 2.3 0 0 1-2.3-2.3V6.8a2.3 2.3 0 0 1 2.3-2.3zM17.2 15.19c-2.21-1.44-3.06-2.55-3.06-3.74a1.61 1.61 0 0 1 3.06-.85 1.61 1.61 0 0 1 3.06 .85c0 1.19-.85 2.29-3.06 3.74z", filled = true, turn = 8f, around = Offset(17f, 12f))))
    /** One a newer server knows is a plug, as is none. */
    fun of(name: String?) = ALL[name] ?: PLUG
}

@Composable fun Drawn(parts: List<Stroked>, modifier: Modifier = Modifier, colour: Color = LocalContentColor.current) {
    val all = remember(parts.map { it.path }) { parts.map { p -> p to PathParser().parsePathString(p.path).toPath().apply { fillType = PathFillType.EvenOdd } } }
    Canvas(modifier) { scale(size.minDimension / 24, Offset.Zero) { for ((p, path) in all) rotate(p.turn, p.around) { drawPath(path, colour, style = if (p.filled) Fill else Stroke(1.8f, cap = StrokeCap.Round, join = StrokeJoin.Round)) } } }
}

/** Something to open or start: a drawing, a name and a few words. */
@Composable fun Tile(name: String, about: String, drawing: List<Stroked>, onClick: () -> Unit, modifier: Modifier = Modifier) = Surface(onClick, modifier.height(156.dp), shape = ClickableSurfaceDefaults.shape(Round), scale = ClickableSurfaceDefaults.scale(focusedScale = 1.03f),
    colors = ClickableSurfaceDefaults.colors(containerColor = Ink.panel, contentColor = Ink.text, focusedContainerColor = Ink.accent, focusedContentColor = Ink.on)) {
    Column(Modifier.fillMaxSize().padding(16.dp), Arrangement.spacedBy(6.dp)) {
        Drawn(drawing, Modifier.size(34.dp))
        Text(name, style = Tight, fontSize = 22.sp, lineHeight = 26.sp, maxLines = 1, overflow = TextOverflow.Ellipsis); Text(about, fontSize = 14.sp, lineHeight = 18.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}
