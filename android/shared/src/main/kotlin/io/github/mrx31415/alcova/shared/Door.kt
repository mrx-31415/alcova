package io.github.mrx31415.alcova.shared

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import io.github.mrx31415.alcova.core.Api
import io.github.mrx31415.alcova.core.Claim
import io.github.mrx31415.alcova.core.Claimed
import io.github.mrx31415.alcova.core.Found
import io.github.mrx31415.alcova.core.Nearby
import io.github.mrx31415.alcova.core.PairDevice
import io.github.mrx31415.alcova.core.Paired
import io.github.mrx31415.alcova.core.Problem
import io.github.mrx31415.alcova.core.say
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.add

/** The servers at home, as they are found. */
class Servers { val found = mutableStateListOf<Found>(); var looking by mutableStateOf(true); internal var round by mutableIntStateOf(0); fun again() { if (!looking) round++ } }
@Composable fun rememberServers(): Servers {
    val s = remember { Servers() }; val context = LocalContext.current
    LaunchedEffect(s.round) {
        s.looking = true; s.found.clear()
        // The same one may come both ways. The one that told its name is worth more.
        fun add(f: Found) { val i = s.found.indexOfFirst { it.at == f.at }; if (i < 0) s.found += f else if (f.name != null) s.found[i] = f }
        launch { Nearby.announced(context).collect(::add) }
        launch { delay(3000); s.looking = false }
        Nearby.asked { withContext(Dispatchers.Main) { add(it) } }
    }
    return s
}

/** A code to sign in with, until someone who is signed in has confirmed it. */
class Pairing { var shown by mutableStateOf<Paired?>(null); internal set; var problem by mutableStateOf<String?>(null); internal set }
@Composable fun rememberPairing(api: Api, device: String, token: (String) -> Unit): Pairing {
    val s = remember(api) { Pairing() }
    LaunchedEffect(api) {
        while (true) try {
            val p = s.shown ?: api.post<PairDevice, Paired>("/pairings", PairDevice(device)).also { s.shown = it }
            s.problem = null
            delay(2000)
            api.post<Claim, Claimed>("/pairings/claim", Claim(p.secret)).token?.let { token(it); return@LaunchedEffect }
        } catch (e: CancellationException) { throw e } catch (e: Exception) {
            // Too old, or the server started again: another code takes its place.
            if (e is Problem && e.status == 404) s.shown = null else { s.problem = say(e); delay(4000) }
        }
    }
    return s
}
