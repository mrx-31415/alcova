package io.github.mrx31415.alcova.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.tv.material3.Text
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.MyPerson
import io.github.mrx31415.alcova.core.asScene
import io.github.mrx31415.alcova.core.outOfTen
import io.github.mrx31415.alcova.core.say
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Ink
import io.github.mrx31415.alcova.shared.Moving
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Round
import io.github.mrx31415.alcova.shared.Tight
import io.github.mrx31415.alcova.shared.heading
import io.github.mrx31415.alcova.shared.rememberSparks
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** One performer: who they are, and their scenes. */
@OptIn(ExperimentalLayoutApi::class)
@Composable fun PersonPage(a: Alcova, api: Api, page: Page.Person) {
    val p = page.known; val l = page.list; val menus = LocalMenus.current; val scope = rememberCoroutineScope(); val liked = rememberSparks(api, performer = page.id)
    var problem by remember { mutableStateOf<String?>(null) }; var tries by remember { mutableIntStateOf(0) }
    LaunchedEffect(tries) { try { page.known = api.get("/performers/${page.id}"); problem = null } catch (e: CancellationException) { throw e } catch (e: Exception) { problem = say(e) } }
    /** Shows at once. If the server doesn't get it, it is as it was. */
    fun mine(now: MyPerson, send: suspend () -> Unit) { val was = page.known ?: return; page.known = was.copy(my = now); scope.launch { try { send(); problem = null } catch (e: CancellationException) { throw e } catch (e: Exception) { page.known = page.known?.copy(my = was.my); problem = "That wasn’t saved. " + say(e) } } }
    LazyVerticalGrid(GridCells.Fixed(4), Modifier.fillMaxSize().testTag("person"), contentPadding = PaddingValues(start = Edge, end = Edge, top = 32.dp, bottom = Edge), horizontalArrangement = Arrangement.spacedBy(20.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
        item("who", { GridItemSpan(maxLineSpan) }) { Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(28.dp)) {
            val face = p?.picture ?: page.picture
            Box(Modifier.size(220.dp, 330.dp).clip(Round).background(Ink.up), Alignment.Center) {
                if (face != null) Moving(api, face, remember(p?.clip) { listOfNotNull(p?.clip?.src) }, a.asking == null && menus.open == null, Modifier.fillMaxSize())
                else Initials(page.name, 60)
            }
            Column(Modifier.weight(1f), Arrangement.spacedBy(10.dp)) {
                Text(heading(p?.name ?: page.name), style = Tight, fontSize = 42.sp, lineHeight = 45.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                p?.disambiguation?.let { Dim(it, lines = 1) }
                p?.also?.ifEmpty { null }?.let { Dim("Also $it", lines = 1) }
                Text((p?.quick.orEmpty() + many(p?.scenes ?: l.total ?: 0)).joinToString("  ·  "), fontSize = 16.sp, maxLines = 1)
                Row(Modifier.padding(vertical = 4.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                    Press(if (p?.my?.favorite == true) "♥\uFE0E  Favourite" else "♡\uFE0E  Favourite", { p?.let { mine(it.my.copy(favorite = !it.my.favorite)) { api.like("performer", it.id, !it.my.favorite) } } }, Modifier.remembered(page, "like", true), strong = p?.my?.favorite == true)
                    Press(p?.my?.rating?.let { "★  ${outOfTen(it)}" } ?: "☆  Rate", { p?.let { x ->
                        fun rate(r: Int?) = mine(x.my.copy(rating = r)) { api.rate("performer", x.id, r) }
                        val now = x.my.rating; val half = now?.let { (it + 2) / 5 * 5 }
                        menus.open = ((100 downTo 10 step 5).map { r -> Option(outOfTen(r), r == half) { rate(r) } } + if (now != null) listOf(Option("Take the rating away") { rate(null) }) else emptyList()).let { all -> Menu("Your rating of ${x.name}", all, all.indexOfFirst { it.now }.takeIf { it >= 0 } ?: 6) }
                    } }, Modifier.remembered(page, "rate"))
                    SparkPress(liked, p?.my?.sparks ?: 0, page)
                }
                liked.problem?.let { Text("$it.", color = Ink.bad) }
                problem?.let { Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) { Text("$it.", color = Ink.bad); if (p == null) Press("Try again", { tries++ }, Modifier.remembered(page, "again")) } }
                p?.facts?.ifEmpty { null }?.let { all -> FlowRow(horizontalArrangement = Arrangement.spacedBy(26.dp), verticalArrangement = Arrangement.spacedBy(8.dp), maxLines = 2) { for ((k, v) in all) Column { Dim(k); Text(v, fontSize = 15.sp, lineHeight = 19.sp, maxLines = 1) } } }
                p?.details?.let { Dim(it, lines = 3) }
            }
        } }
        if (liked.places.isNotEmpty()) item("sparks", { GridItemSpan(maxLineSpan) }) { Column { Heading("Sparks"); SparkRow(a, api, page, liked.places, edge = 4.dp) } }
        item("scenes", { GridItemSpan(maxLineSpan) }) { l.problem.let { why -> if (why == null) Heading("Scenes") else Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) { Text("$why.", color = Ink.bad); Press("Try again", { l.need(0) }, Modifier.remembered(page, "more")) } } }
        items(l.total ?: if (l.problem == null) 4 else 0, { "s$it" }) { i -> LaunchedEffect(i, l[i] != null) { l.need(i); a.ahead(l, i + 8..i + 15) }; Box { SceneCard(api, l[i], Modifier.remembered(page, "s-$i"), { a.go(Page.Scene(it.asScene())) }) } }
    }
}
