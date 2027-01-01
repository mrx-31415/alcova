package io.github.mrx31415.alcova.shared

import android.view.TextureView
import android.content.Context
import androidx.annotation.OptIn
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import coil3.SingletonImageLoader
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.size.Size
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Card
import io.github.mrx31415.alcova.core.Pair2
import io.github.mrx31415.alcova.core.Soon
import io.github.mrx31415.alcova.core.films
import kotlinx.coroutines.delay

/** Gets the pictures of who may come next, and the clips for the two likeliest. In a quick round there is hardly a second for it, so the pictures don’t wait. The clips do, for the two that are there. */
suspend fun ready(context: Context, api: Api, coming: List<Pair2>) {
    val sides = coming.flatMap { listOf(it.left, it.right) }
    for (p in sides.flatMap { s -> s.scenes.take(4).mapNotNull { it.cover } + listOfNotNull(s.picture) }.distinct()) SingletonImageLoader.get(context).enqueue(ImageRequest.Builder(context).data(api.picture(p, 480)).size(Size.ORIGINAL).build())
    delay(800); Soon.fetch(context, api, sides.take(4).flatMap { s -> s.scenes.take(4).filter { it.preview }.map { "/api/v1/scenes/${it.id}/preview" } })
}

/** The previews of these scenes, one after another and without sound. Until one moves, and for those without, their covers. */
@Composable fun Clips(api: Api, scenes: List<Card>, on: Boolean, modifier: Modifier = Modifier, /** Until the films begin */ wait: Long = 0) {
    val films = remember(scenes) { scenes.filter { it.preview } }
    var at by remember(scenes) { mutableIntStateOf(0) }
    val cover = (if (films.isEmpty()) scenes.getOrNull(at) else films.getOrNull(at))?.cover ?: scenes.firstNotNullOfOrNull { it.cover }
    if (films.isEmpty()) LaunchedEffect(scenes, on) { while (on && scenes.size > 1) { delay(4000); at = (at + 1) % scenes.size } }
    Moving(api, cover, remember(films) { films.map { "/api/v1/scenes/${it.id}/preview" } }, on, modifier, wait) { at = it }
}

/** A picture, and over it these films one after another, without sound. It stays if none can be played. */
@OptIn(UnstableApi::class)
@Composable fun Moving(api: Api, picture: String?, paths: List<String>, on: Boolean, modifier: Modifier = Modifier, /** Until they begin, such as while something moves on the screen */ wait: Long = 0, turned: (Int) -> Unit = {}) = Box(modifier) {
    picture?.let { AsyncImage(api.picture(it, 480), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
    // Once there, the player stays, also while there is only a picture to show.
    var used by remember { mutableStateOf(false) }; if (paths.isNotEmpty() && !used) used = true
    if (!used) return@Box
    val context = LocalContext.current; val life = LocalLifecycleOwner.current.lifecycle
    var moves by remember(paths) { mutableStateOf(false) }; var ready by remember(paths) { mutableStateOf(false) }; var shown by remember { mutableStateOf(true) }
    // Several play beside each other, so each keeps little ready, and where the device has no decoder left it tries a slower one.
    val player = remember { ExoPlayer.Builder(context, DefaultRenderersFactory(context).setEnableDecoderFallback(true)).setLoadControl(DefaultLoadControl.Builder().setBufferDurationsMs(3000, 8000, 250, 500).build()).build().apply { volume = 0f; repeatMode = Player.REPEAT_MODE_ALL } }
    DisposableEffect(player) { onDispose { player.release() } }
    // The same player for the next films: making one and letting go of it holds up the whole screen.
    LaunchedEffect(player, paths) { if (paths.isEmpty()) return@LaunchedEffect; delay(wait); player.setMediaSources(films(api, paths)); player.prepare(); ready = true }
    DisposableEffect(player, paths) {
        val l = object : Player.Listener {
            override fun onRenderedFirstFrame() { if (ready) moves = true }
            override fun onMediaItemTransition(item: MediaItem?, reason: Int) { turned(player.currentMediaItemIndex) }
            // It is only there to look at, so the picture does as well.
            override fun onPlayerError(e: PlaybackException) { moves = false }
        }
        player.addListener(l)
        onDispose { player.removeListener(l) }
    }
    LifecycleEventEffect(Lifecycle.Event.ON_START) { shown = true }; LifecycleEventEffect(Lifecycle.Event.ON_STOP) { shown = false }
    LaunchedEffect(player, on, shown, ready) { player.playWhenReady = on && ready && shown && life.currentState.isAtLeast(Lifecycle.State.STARTED) }
    AndroidView({ TextureView(it).also(player::setVideoTextureView) }, Modifier.fillMaxSize().alpha(if (moves) 1f else 0f))
}
