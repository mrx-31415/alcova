package io.github.mrx31415.alcova.phone

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import io.github.mrx31415.alcova.shared.Alcova
import io.github.mrx31415.alcova.shared.Door
import io.github.mrx31415.alcova.shared.Page
import io.github.mrx31415.alcova.shared.Tab

class MainActivity : ComponentActivity() {
    private val alcova: Alcova by viewModels()
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Made here, as it puts on the chosen theme: while drawing would be too late for what is drawn already.
        val alcova = alcova
        setContent {
            // The signs in Android's own bars have to be seen on the page's colour.
            LaunchedEffect(alcova.light) { val c = android.graphics.Color.TRANSPARENT; val s = if (alcova.light) SystemBarStyle.light(c, c) else SystemBarStyle.dark(c); enableEdgeToEdge(s, s) }
            Look { App(alcova) }
        }
    }
}

@Composable fun App(a: Alcova) {
    when (val d = a.door) {
        Door.Opening -> Box(Modifier.fillMaxSize())
        is Door.Address -> AddressPage(d.typed, d.problem, a::connect)
        is Door.Trouble -> Middle { Heading("No connection"); Dim("${d.problem}."); Press("Try again", { a.open() }, strong = true); Press("Another server", a::otherServer) }
        is Door.SignIn -> SignInPage(d.api, a.device, { a.signedIn(d.api, it) }, a::otherServer)
        is Door.In -> {
            BackHandler(a.pages.size > 1 || a.tab != Tab.Home) { a.back() }
            LifecycleEventEffect(Lifecycle.Event.ON_START) { a.refresh() }
            // Each page keeps how far it was scrolled while another is over it.
            val kept = rememberSaveableStateHolder(); val i = a.pages.lastIndex; val p = a.pages[i]
            kept.SaveableStateProvider(i) { key(i, p) { when (p) {
                is Page.Main -> MainPage(a, d.api)
                is Page.Scene -> ScenePage(a, d.api, p)
                is Page.Some -> SomePage(a, d.api, p)
                is Page.Made -> MadePage(a, d.api, p)
                is Page.Seen -> SeenPage(a, d.api, p)
                is Page.Play -> PlayPage(a, d.api, p) { a.back() }
            } } }
        }
    }
}
