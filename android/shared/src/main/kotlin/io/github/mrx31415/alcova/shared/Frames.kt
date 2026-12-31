package io.github.mrx31415.alcova.shared

import android.graphics.BitmapFactory
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import io.github.mrx31415.alcova.core.Api
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Frames of a video that follow a finger: always the newest place, one question at a time, and the exact frame once the finger rests. */
class Frames(private val api: Api, private val scene: Long, private val scope: CoroutineScope) {
    var picture by mutableStateOf<ImageBitmap?>(null); private set
    private var want: Double? = null; private var small = false; private var exact = false
    private var last: Pair<Double, Boolean>? = null; private var work: Job? = null; private var rest: Job? = null

    /** `small`: the steps are small, so a frame that is some seconds off is no use. */
    fun to(at: Double, small: Boolean) {
        val t = Math.round(at * 10) / 10.0; this.small = small
        if (t == want) return
        want = t; exact = false; ask(); rest?.cancel(); rest = scope.launch { delay(160); exact = true; ask() }
    }
    private fun ask() { if (work?.isActive != true) work = scope.launch { while (true) {
        val t = want ?: break; val e = exact
        if (last != t to e) try {
            val b = api.bytes("/scenes/$scene/frame?at=$t" + if (e) "&exact=true" else if (small) "&near=true" else "")
            val p = withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(b, 0, b.size)?.asImageBitmap() }
            if (want != null && p != null) { picture = p; last = t to e }
        } catch (x: CancellationException) { throw x } catch (_: Exception) { /* The small pictures are still there. */ }
        if (want == t && exact == e) break
    } } }
    /** The finger is gone. The last one stays until it is cleared. */
    fun stop() { want = null; rest?.cancel() }
    fun clear() { stop(); picture = null; last = null }
}
@Composable fun rememberFrames(api: Api, scene: Long): Frames { val scope = rememberCoroutineScope(); return remember(api, scene) { Frames(api, scene, scope) } }
