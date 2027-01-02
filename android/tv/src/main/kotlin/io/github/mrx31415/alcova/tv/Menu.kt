package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.ClickableSurfaceDefaults
import androidx.tv.material3.Surface
import androidx.tv.material3.Text
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.round

class Option(val label: String, /** The one in use */ val now: Boolean = false, /** In front of it */ val icon: List<Stroked>? = null, /** Above it, where a part of the list begins */ val head: String? = null, val act: () -> Unit)
/** A short list over the page, to choose one from. */
class Menu(val title: String, val options: List<Option>, /** Where the focus begins */ val start: Int = options.indexOfFirst { it.now }.coerceAtLeast(0))
class Menus { var open by mutableStateOf<Menu?>(null); /** What gets the focus once the menu is gone, if not what had it before */ var then: String? = null }
val LocalMenus = staticCompositionLocalOf { Menus() }

val OK = listOf(Key.DirectionCenter, Key.Enter, Key.NumPadEnter)

/** Drawn in the page's own window and not in one of its own, as the lock has to be over it. */
@Composable fun MenuOver(menus: Menus, page: Page) {
    val m = menus.open
    var under by remember { mutableStateOf<Pair<Page, String?>?>(null) }
    // The page gets the focus back where it was. Meanwhile Android may have given it to something else on it, such as after the lock.
    LaunchedEffect(m) { if (m != null) { under = page to page.focus; menus.then = null } else under?.let { (p, was) -> under = null; p.focus = menus.then ?: was; menus.then = null; p.returning++ } }
    if (m == null) return
    BackHandler { menus.open = null }
    val start = m.start; val first = remember(m) { FocusRequester() }
    // The menu may open while OK is held down. Letting go of it, or holding on, isn't a choice.
    var fresh by remember(m) { mutableStateOf(false) }
    Box(Modifier.fillMaxSize().background(Color(0x99000000)).onPreviewKeyEvent { e ->
        if (e.key !in OK) return@onPreviewKeyEvent false
        if (e.type == KeyEventType.KeyDown && e.nativeKeyEvent.repeatCount == 0) fresh = true
        !fresh
    }, Alignment.Center) {
        Column(Modifier.width(400.dp).clip(round(22)).background(Ink.bg).border(1.dp, Ink.line, round(22)).padding(vertical = 18.dp).focusProperties { onExit = { if (menus.open === m) cancelFocusChange() } }.focusGroup().testTag("menu"), Arrangement.spacedBy(8.dp)) {
            Text(m.title, Modifier.padding(horizontal = 24.dp), color = Ink.dim, fontSize = 14.sp, lineHeight = 19.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            LazyColumn(Modifier.heightIn(max = 340.dp), rememberLazyListState((start - 2).coerceAtLeast(0)), contentPadding = PaddingValues(horizontal = 12.dp)) {
                itemsIndexed(m.options) { i, o ->
                    if (i == start) LaunchedEffect(m) { runCatching { first.requestFocus() } }
                    o.head?.let { Text(it, Modifier.padding(start = 14.dp, top = if (i == 0) 4.dp else 14.dp, bottom = 6.dp), color = Ink.dim, fontSize = 13.sp, fontWeight = FontWeight.SemiBold) }
                    Surface({ menus.open = null; o.act() }, Modifier.fillMaxWidth().then(if (i == start) Modifier.focusRequester(first) else Modifier), shape = ClickableSurfaceDefaults.shape(round(12)), scale = ClickableSurfaceDefaults.scale(focusedScale = 1f),
                        colors = ClickableSurfaceDefaults.colors(containerColor = Color.Transparent, contentColor = Ink.text, focusedContainerColor = Ink.accent, focusedContentColor = Ink.on)) {
                        Row(Modifier.padding(horizontal = 14.dp, vertical = 10.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) { o.icon?.let { Drawn(it, Modifier.size(20.dp)) }; Text((if (o.now) "✓  " else "") + o.label, fontSize = 16.sp, lineHeight = 21.sp, fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis) }
                    }
                }
            }
        }
    }
}
