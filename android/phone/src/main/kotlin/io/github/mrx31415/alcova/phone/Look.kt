package io.github.mrx31415.alcova.phone

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Card
import io.github.mrx31415.alcova.core.day
import io.github.mrx31415.alcova.core.time
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.colour
import kotlin.math.min

/** How far everything is from the side of the screen. */
val Side = 16.dp

@Composable fun Look(content: @Composable () -> Unit) = MaterialTheme(
    colorScheme = darkColorScheme(primary = Ink.accent, onPrimary = Ink.on, background = Ink.bg, onBackground = Ink.text, surface = Ink.bg, onSurface = Ink.text, surfaceVariant = Ink.up, onSurfaceVariant = Ink.dim, surfaceContainer = Ink.panel, secondary = Ink.accent, onSecondary = Ink.on, secondaryContainer = Ink.up, onSecondaryContainer = Ink.accent, outline = Ink.dim, error = Ink.bad),
) { Surface(Modifier.fillMaxSize(), color = Ink.bg, contentColor = Ink.text) { content() } }

@Composable fun Heading(text: String, modifier: Modifier = Modifier) = Text(text, modifier, fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
@Composable fun Dim(text: String, modifier: Modifier = Modifier, lines: Int = Int.MAX_VALUE) = Text(text, modifier, color = Ink.dim, fontSize = 14.sp, lineHeight = 20.sp, maxLines = lines, overflow = TextOverflow.Ellipsis)
@Composable fun Press(label: String, onClick: () -> Unit, modifier: Modifier = Modifier, strong: Boolean = false) = Surface(onClick, modifier, shape = Round, color = if (strong) Ink.accent else Ink.up, contentColor = if (strong) Ink.on else Ink.text) {
    // As high as a finger needs.
    Box(Modifier.heightIn(min = 48.dp).padding(horizontal = 18.dp), Alignment.Center) { Text(label, Modifier.padding(vertical = 6.dp), fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis) }
}
@Composable fun Sign(id: Int, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, size: Dp = 24.dp, colour: Color = Ink.text) = IconButton(onClick, modifier) { Icon(painterResource(id), label, Modifier.size(size), tint = colour) }
@Composable fun Middle(content: @Composable ColumnScope.() -> Unit) = Column(Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(24.dp), Arrangement.spacedBy(16.dp, Alignment.CenterVertically), Alignment.CenterHorizontally, content)
/** A page over the others, with the way back at its top. */
@Composable fun Over(title: String, back: () -> Unit, sub: String? = null, content: @Composable () -> Unit) = Column(Modifier.fillMaxSize().statusBarsPadding()) {
    Row(Modifier.fillMaxWidth().padding(end = Side), verticalAlignment = Alignment.CenterVertically) { Sign(R.drawable.back, "Back", back); Column { Text(title, fontSize = 18.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis); sub?.let { Dim(it, lines = 1) } } }
    content()
}
@Composable fun Trouble(problem: String, again: () -> Unit) = Row(Modifier.padding(horizontal = Side, vertical = 8.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) { Text("$problem.", Modifier.weight(1f), color = Ink.bad); Press("Try again", again) }

@Composable fun PictureCard(name: String, sub: String, modifier: Modifier, ratio: Float, onClick: () -> Unit, picture: @Composable () -> Unit) = Column(modifier.clip(Round).clickable(onClickLabel = name, onClick = onClick)) {
    Box(Modifier.fillMaxWidth().aspectRatio(ratio).clip(Round).background(Ink.panel)) { picture() }
    Text(name, Modifier.padding(top = 6.dp), fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis); Dim(sub, lines = 1)
}
/** A scene in a list. Its place is there before the scene is, so nothing moves when it comes. */
@Composable fun SceneCard(api: Api, card: Card?, modifier: Modifier = Modifier, sub: String? = null, onClick: (Card) -> Unit) = PictureCard(card?.title ?: "", sub ?: listOfNotNull(card?.studio?.name, card?.date?.let(::day)).joinToString(" · "), modifier.testTag("card"), 16f / 9, { card?.let(onClick) }) {
    card?.cover?.let { AsyncImage(api.picture(it, 480), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
    val length = card?.duration
    if (length != null) Box(Modifier.fillMaxSize()) {
        Text(time(length), Modifier.align(Alignment.BottomEnd).padding(6.dp).clip(RoundedCornerShape(5.dp)).background(Color(0xb3000000)).padding(horizontal = 6.dp, vertical = 1.dp), color = Color.White, fontSize = 12.sp)
        if (card.my.resumeAt > 0) Box(Modifier.align(Alignment.BottomStart).fillMaxWidth((card.my.resumeAt / length).toFloat().coerceIn(0f, 1f)).height(4.dp).background(Ink.accent))
    }
}
/** It keeps its text itself. Handed back from outside with each letter, some went missing when typing was faster than the screen. */
@Composable fun Field(value: String, change: (String) -> Unit, hint: String, done: () -> Unit, modifier: Modifier = Modifier, type: KeyboardType = KeyboardType.Text, action: ImeAction = ImeAction.Done) {
    val s = rememberTextFieldState(value); val changed by rememberUpdatedState(change)
    LaunchedEffect(s) { snapshotFlow { s.text.toString() }.collect { changed(it) } }
    OutlinedTextField(s, modifier.fillMaxWidth(), label = { Text(hint) }, lineLimits = TextFieldLineLimits.SingleLine, shape = Round, keyboardOptions = KeyboardOptions(keyboardType = type, imeAction = action, autoCorrectEnabled = false), onKeyboardAction = { done() })
}
