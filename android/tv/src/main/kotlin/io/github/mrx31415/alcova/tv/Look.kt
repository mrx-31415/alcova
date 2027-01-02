package io.github.mrx31415.alcova.tv

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import androidx.tv.material3.Border
import androidx.tv.material3.ClickableSurfaceDefaults
import androidx.tv.material3.MaterialTheme
import androidx.tv.material3.Surface
import androidx.tv.material3.SurfaceDefaults
import androidx.tv.material3.Tab
import androidx.tv.material3.TabDefaults
import androidx.tv.material3.TabRow
import androidx.tv.material3.Text
import androidx.tv.material3.Typography
import androidx.tv.material3.darkColorScheme
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Card
import io.github.mrx31415.alcova.core.day
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Behind
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Name
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.Tight
import io.github.mrx31415.alcova.shared.archivo
import io.github.mrx31415.alcova.shared.heading
import io.github.mrx31415.alcova.shared.round
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first

/** The edge of a television may be cut off, so nothing that matters is there. */
val Edge = 48.dp

@Composable fun Look(a: Alcova, content: @Composable () -> Unit) = MaterialTheme(
    colorScheme = darkColorScheme(primary = Ink.accent, onPrimary = Ink.on, background = Ink.bg, onBackground = Ink.text, surface = Ink.bg, onSurface = Ink.text, surfaceVariant = Ink.up, onSurfaceVariant = Ink.dim, border = Ink.accent),
    // What isn't said otherwise is written in this.
    typography = Typography().let { it.copy(bodyLarge = it.bodyLarge.copy(fontFamily = archivo(), letterSpacing = 0.sp)) },
) { Surface(Modifier.fillMaxSize(), colors = SurfaceDefaults.colors(Ink.bg, Ink.text), shape = RectangleShape) { Behind(a); content() } }

/** The name of a page, with how many there are. */
@Composable fun Title(text: String, count: Int? = null, modifier: Modifier = Modifier) = Row(modifier, Arrangement.spacedBy(10.dp)) {
    Text(heading(text), Modifier.alignByBaseline(), style = Tight, fontSize = 32.sp, lineHeight = 36.sp, maxLines = 1); count?.let { Text("%,d".format(it), Modifier.alignByBaseline(), color = Ink.dim, fontSize = 15.sp) }
}
@Composable fun Heading(text: String, modifier: Modifier = Modifier) = Text(heading(text), modifier, style = Tight, fontSize = 23.sp, lineHeight = 28.sp)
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
    val was = remember { page?.returning }
    LaunchedEffect(page?.returning) { if (page == null) return@LaunchedEffect
        // Something was over the page and is gone.
        if (page.returning != was) { if (page.focus == key) runCatching { me.requestFocus() } }
        else if (page.wanted == key || page.wanted == null && page.focus == null && first) { runCatching { me.requestFocus() }; page.wanted = null } }
    return focusRequester(me).onFocusChanged { if (it.isFocused) { if (page?.wanted == null) page?.focus = key; page?.held = true } }
}

@Composable fun Press(label: String, onClick: () -> Unit, modifier: Modifier = Modifier, strong: Boolean = false, icon: List<Stroked>? = null) = Surface(
    onClick = onClick, modifier = modifier, shape = ClickableSurfaceDefaults.shape(round(12)), scale = ClickableSurfaceDefaults.scale(focusedScale = 1.04f),
    colors = ClickableSurfaceDefaults.colors(containerColor = if (strong) Ink.up else Ink.panel, contentColor = Ink.text, focusedContainerColor = Ink.accent, focusedContentColor = Ink.on),
    border = ClickableSurfaceDefaults.border(border = Border(BorderStroke(1.dp, Ink.line), shape = round(12)), focusedBorder = Border.None),
) { Row(Modifier.padding(horizontal = 18.dp, vertical = 9.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) { icon?.let { Drawn(it, Modifier.size(18.dp)) }; Text(label, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1) } }

/** What a card has around it once it has the focus. */
@Composable private fun around() = ClickableSurfaceDefaults.border(focusedBorder = Border(BorderStroke(3.dp, Ink.accent), inset = 0.dp, shape = Round))

/** A picture that can be pressed, for anything but scenes, with its name on the same card. */
@Composable fun PictureCard(name: String, sub: String, modifier: Modifier, ratio: Float, onClick: () -> Unit, /** OK held down */ onHold: (() -> Unit)? = null, picture: @Composable () -> Unit) = Surface(
    onClick, modifier.semantics { contentDescription = "$name, $sub" }, onLongClick = onHold, shape = ClickableSurfaceDefaults.shape(Round), scale = ClickableSurfaceDefaults.scale(focusedScale = 1.05f),
    colors = ClickableSurfaceDefaults.colors(containerColor = Ink.panel, focusedContainerColor = Ink.up, contentColor = Ink.text, focusedContentColor = Ink.text), border = around(),
) { Column {
    Box(Modifier.fillMaxWidth().aspectRatio(ratio)) { picture() }
    Column(Modifier.padding(start = 10.dp, end = 10.dp, top = 7.dp, bottom = 9.dp)) { Text(name, style = Name, fontSize = 15.sp, lineHeight = 19.sp, maxLines = 1, overflow = TextOverflow.Ellipsis); Text(sub, color = Ink.dim, fontSize = 12.5.sp, lineHeight = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis) }
} }

/** A scene in a list, with what is known of it on its picture. Its place is there before the scene is, so nothing moves when it comes. */
@Composable fun SceneCard(api: Api, card: Card?, modifier: Modifier = Modifier, onClick: (Card) -> Unit, /** Why it is here, under it */ sub: String? = null) = Column(modifier) {
    Surface(
        onClick = { card?.let(onClick) },
        modifier = Modifier.fillMaxWidth().aspectRatio(16f / 9).testTag("card").semantics { contentDescription = card?.title ?: "Loading" },
        shape = ClickableSurfaceDefaults.shape(Round), scale = ClickableSurfaceDefaults.scale(focusedScale = 1.05f),
        colors = ClickableSurfaceDefaults.colors(containerColor = Ink.panel, focusedContainerColor = Ink.panel), border = around(),
    ) {
        if (card != null) {
            card.cover?.let { AsyncImage(api.picture(it, 480), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
            val length = card.duration; val white = Color(0xc4ffffff)
            Column(Modifier.align(Alignment.BottomStart).fillMaxWidth().background(Brush.verticalGradient(0f to Color.Transparent, .55f to Color(0xb8000000), 1f to Color(0xb8000000))).padding(start = 11.dp, end = 11.dp, top = 36.dp, bottom = 9.dp)) {
                val from = card.studio?.name; val date = card.date?.let(::day)
                if (from != null || date != null) Row { from?.let { Text(it, Modifier.weight(1f, false), color = Ink.playAccent, fontSize = 11.5.sp, lineHeight = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis) }; date?.let { Text((if (from != null) "  ·  " else "") + it, color = white, fontSize = 11.5.sp, lineHeight = 15.sp, maxLines = 1) } }
                Text(card.title, color = Color.White, style = Name, fontSize = 15.5.sp, lineHeight = 19.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (card.performers.isNotEmpty()) Text(card.performers.joinToString { it.name }, color = white, fontSize = 12.sp, lineHeight = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (length != null) Text((if ((card.height ?: 0) >= 2000) "4K  " else "") + time(length), Modifier.align(Alignment.TopEnd).padding(7.dp).clip(round(7)).background(Color(0xb3000000)).padding(horizontal = 6.dp, vertical = 1.dp), color = Color.White, fontSize = 11.5.sp, lineHeight = 16.sp, fontWeight = FontWeight.SemiBold)
            if (length != null && card.my.resumeAt > 0) Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(4.dp).background(Color(0x66000000))) { Box(Modifier.fillMaxWidth((card.my.resumeAt / length).toFloat().coerceIn(0f, 1f)).height(4.dp).background(Ink.playAccent)) }
        }
    }
    sub?.let { Dim(it, Modifier.padding(top = 7.dp), lines = 1) }
}

/** A whole row that can be pressed, without a colour of its own until it has the focus. */
@Composable fun Wide(onClick: () -> Unit, modifier: Modifier = Modifier, /** Free space at both sides */ side: Dp = Edge - 12.dp, content: @Composable () -> Unit) = Surface(onClick, Modifier.padding(horizontal = side).fillMaxWidth().then(modifier), shape = ClickableSurfaceDefaults.shape(Round), scale = ClickableSurfaceDefaults.scale(focusedScale = 1f),
    colors = ClickableSurfaceDefaults.colors(containerColor = Color.Transparent, focusedContainerColor = Ink.panel, contentColor = Ink.text, focusedContentColor = Ink.text), border = ClickableSurfaceDefaults.border(focusedBorder = Border(BorderStroke(2.dp, Ink.accent), shape = Round))) { content() }

/** Names in a row, of which one is on. Having the focus is what turns one on. */
@Composable fun Pills(names: List<String>, at: Int, onAt: (Int) -> Unit, page: Page, key: String, modifier: Modifier = Modifier, me: FocusRequester = remember { FocusRequester() }) =
    // The focus comes to the one that is on, not to whichever name is nearest.
    TabRow(at, modifier.focusProperties { onEnter = { runCatching { me.requestFocus() } } }.focusGroup(), separator = { Spacer(Modifier.width(4.dp)) },
        indicator = { places, focused -> places.getOrNull(at)?.let { p -> Box(Modifier.fillMaxWidth().wrapContentSize(Alignment.BottomStart).offset(x = animateDpAsState(p.left).value).width(animateDpAsState(p.right - p.left).value).height(p.bottom - p.top).zIndex(-1f).background(if (focused) Ink.accent else Ink.up, round(20))) } }) {
        names.forEachIndexed { i, n -> Tab(i == at, { onAt(i) }, Modifier.testTag("$key-$i").remembered(page, "$key-$i", i == at).then(if (i == at) Modifier.focusRequester(me) else Modifier),
            colors = TabDefaults.pillIndicatorTabColors(contentColor = Ink.dim, inactiveContentColor = Ink.dim, selectedContentColor = Ink.text, focusedContentColor = Ink.text, focusedSelectedContentColor = Ink.on)) { Text(n, Modifier.padding(horizontal = 14.dp, vertical = 7.dp), fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold) } }
    }

/** For someone without a picture. */
@Composable fun Initials(name: String, size: Int) = Box(Modifier.fillMaxSize().background(Ink.up), Alignment.Center) { Text(name.split(' ').filter(String::isNotEmpty).take(2).joinToString("") { it.take(1) }, style = Tight, color = Ink.dim, fontSize = size.sp) }
