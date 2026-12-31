package io.github.mrx31415.alcova.shared

import android.view.TextureView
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
import coil3.compose.AsyncImage
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Card
import io.github.mrx31415.alcova.core.previews
import kotlinx.coroutines.delay

/** The previews of these scenes, one after another and without sound. Until one moves, and for those without, their covers. */
@OptIn(UnstableApi::class)
@Composable fun Clips(api: Api, scenes: List<Card>, on: Boolean, modifier: Modifier = Modifier) {
    val context = LocalContext.current; val life = LocalLifecycleOwner.current.lifecycle
    val films = remember(scenes) { scenes.filter { it.preview } }
    var at by remember(scenes) { mutableIntStateOf(0) }; var moves by remember(scenes) { mutableStateOf(false) }; var shown by remember { mutableStateOf(true) }
    val cover = (if (films.isEmpty()) scenes.getOrNull(at) else films.getOrNull(at))?.cover ?: scenes.firstNotNullOfOrNull { it.cover }
    Box(modifier) {
        cover?.let { AsyncImage(api.picture(it, 480), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
        if (films.isEmpty()) LaunchedEffect(scenes, on) { while (on && scenes.size > 1) { delay(4000); at = (at + 1) % scenes.size } }
        else {
            val player = remember { 
                // Several play beside each other, so each keeps little ready, and where the device has no decoder left it tries a slower one.
                ExoPlayer.Builder(context, DefaultRenderersFactory(context).setEnableDecoderFallback(true)).setLoadControl(DefaultLoadControl.Builder().setBufferDurationsMs(3000, 8000, 250, 500).build()).build().apply { volume = 0f; repeatMode = Player.REPEAT_MODE_ALL } }
            DisposableEffect(player) { onDispose { player.release() } }
            DisposableEffect(player, scenes) {
                val l = object : Player.Listener {
                    override fun onRenderedFirstFrame() { moves = true }
                    override fun onMediaItemTransition(item: MediaItem?, reason: Int) { at = player.currentMediaItemIndex }
                    // It is only there to look at, so the covers do as well.
                    override fun onPlayerError(e: PlaybackException) { moves = false }
                }
                player.addListener(l); player.setMediaSources(previews(api, films)); player.prepare()
                onDispose { player.removeListener(l) }
            }
            LifecycleEventEffect(Lifecycle.Event.ON_START) { shown = true }; LifecycleEventEffect(Lifecycle.Event.ON_STOP) { shown = false }
            LaunchedEffect(player, on, shown) { player.playWhenReady = on && shown && life.currentState.isAtLeast(Lifecycle.State.STARTED) }
            AndroidView({ TextureView(it).also(player::setVideoTextureView) }, Modifier.fillMaxSize().alpha(if (moves) 1f else 0f))
        }
    }
}
