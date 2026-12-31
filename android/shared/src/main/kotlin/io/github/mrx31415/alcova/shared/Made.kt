package io.github.mrx31415.alcova.shared

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.unit.dp
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.MyPage
import io.github.mrx31415.alcova.core.Problem
import io.github.mrx31415.alcova.core.ShownPage
import io.github.mrx31415.alcova.core.say
import kotlinx.coroutines.CancellationException

/** A plugin's page as it is loaded. What an app draws of it is its own business. */
class Making { var shown by mutableStateOf<ShownPage?>(null); internal set; var problem by mutableStateOf<String?>(null); internal set; internal var round by mutableIntStateOf(0); fun again() { round++ }
    /** The cards its blocks name. */
    val cards get() = shown?.scenes.orEmpty().associateBy { it.id } }
@Composable fun rememberMade(api: Api, of: MyPage): Making {
    val s = remember(api, of) { Making() }
    LaunchedEffect(s, s.round) {
        try { s.shown = api.get("/me/pages/${of.plugin}/${of.id}"); s.problem = null } catch (e: CancellationException) { throw e }
        catch (e: Exception) { s.problem = if (e is Problem && e.status == 404) "This page isn't there now. It may be on its way again after a change" else say(e) }
    }
    return s
}

/** A bar from the left, as long as its part of the longest one. */
@Composable fun Bar(part: Double, modifier: Modifier = Modifier, colour: Color = Ink.accent) = Canvas(modifier.height(10.dp)) { drawRoundRect(colour, size = Size((size.width * part.toFloat().coerceIn(0f, 1f)).coerceAtLeast(2.dp.toPx()), size.height), cornerRadius = CornerRadius(3.dp.toPx())) }
/** A line through the values, with a gap where one is unknown. */
@Composable fun Line(values: List<Double?>, most: Double, modifier: Modifier = Modifier, colour: Color = Ink.accent) = Canvas(modifier.height(30.dp)) {
    val edge = 2.dp.toPx(); fun at(i: Int, v: Double) = Offset(if (values.size > 1) size.width * i / (values.size - 1) else size.width / 2, edge + (size.height - 2 * edge) * (1 - (v / most).toFloat()))
    for ((i, v) in values.withIndex()) {
        if (v == null) continue
        val before = values.getOrNull(i - 1)
        if (before != null) drawLine(colour, at(i - 1, before), at(i, v), 2.dp.toPx(), StrokeCap.Round)
        else if (values.getOrNull(i + 1) == null) drawCircle(colour, 2.dp.toPx(), at(i, v))
    }
}
